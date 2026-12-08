// The local server: socket, token, session file and framing.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The local server.
//!
//! The server thread only accepts, authenticates, frames and forwards. Every request becomes a
//! [`Job`] handed to the `forward` function the shell supplies, which delivers it to the UI
//! thread; the answer comes back over a one-shot channel. Nothing here touches an app or a
//! window.
//!
//! **Where it listens.** A Unix domain socket in a per-user folder (mode 0700, socket 0600) on
//! Linux and macOS; `127.0.0.1` on an ephemeral port on Windows. No setting changes the bind
//! address. **Who may talk.** One client at a time (a second gets `busy`). The first line must be
//! `hello` with the session token, which is 32 random bytes in hex, written only to the session
//! file (mode 0600); it is compared in constant time. A wrong token closes the connection, and
//! the third wrong token stops the server.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{Value, json};

use crate::dispatch::SessionInfo;
use crate::log;
use crate::protocol::{
	DriveError, Envelope, ErrorCode, LogLevel, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, PROTOCOL,
	Request, reply_line,
};

/// How many wrong tokens stop the server.
pub const MAX_AUTH_FAILURES: usize = 3;

/// How long the server waits for the UI thread to answer an ordinary request.
pub const UI_TIMEOUT: Duration = Duration::from_secs(30);

/// A request on its way to the UI thread.
pub struct Job {
	/// What was asked.
	pub request: Request,
	/// Where the answer goes.
	pub reply: mpsc::Sender<Result<Value, DriveError>>,
}

/// Delivers a job to the UI thread. Returns `false` when the app is gone.
pub type Forward = Arc<dyn Fn(Job) -> bool + Send + Sync>;

/// How the server is reached.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Transport {
	/// A Unix socket where there are Unix sockets, loopback TCP elsewhere.
	Auto,
	/// Loopback TCP. For tests on a Unix host.
	Tcp,
}

/// What the server needs.
pub struct ServerOptions {
	/// The app, for the session file.
	pub info: SessionInfo,
	/// How a request reaches the UI thread.
	pub forward: Forward,
	/// The transport.
	pub transport: Transport,
	/// The session folder; the per-user folder if absent.
	pub dir: Option<PathBuf>,
}

/// A running server. Dropping it stops it and removes the session file.
pub struct ServerHandle {
	/// Where it listens: `unix:/path` or `tcp:127.0.0.1:port`.
	pub endpoint: String,
	/// The session token.
	pub token: String,
	/// The session file.
	pub session_file: PathBuf,
	stopped: Arc<AtomicBool>,
	wake: Endpoint,
	socket: Option<PathBuf>,
	/// A session folder the caller named: removed when it is empty on stop.
	own_dir: Option<PathBuf>,
	thread: Option<JoinHandle<()>>,
}

impl ServerHandle {
	/// Whether the server has stopped (after too many wrong tokens, or `stop`).
	pub fn is_stopped(&self) -> bool {
		self.stopped.load(Ordering::SeqCst)
	}

	/// Stops the server and removes its files.
	pub fn stop(&mut self) {
		self.stopped.store(true, Ordering::SeqCst);
		// Unblock `accept` by connecting once.
		let _ = self.wake.connect();
		if let Some(thread) = self.thread.take() {
			let _ = thread.join();
		}
		let _ = std::fs::remove_file(&self.session_file);
		if let Some(socket) = &self.socket {
			let _ = std::fs::remove_file(socket);
			// A socket in a folder of its own takes the folder with it.
			if socket.file_name().is_some_and(|name| name == "s.sock")
				&& let Some(parent) = socket.parent()
			{
				let _ = std::fs::remove_dir(parent);
			}
		}
		if let Some(dir) = &self.own_dir {
			let _ = std::fs::remove_dir(dir);
		}
	}
}

impl Drop for ServerHandle {
	fn drop(&mut self) {
		self.stop();
	}
}

#[derive(Clone)]
enum Endpoint {
	#[cfg(unix)]
	Unix(PathBuf),
	Tcp(SocketAddr),
}

impl Endpoint {
	fn connect(&self) -> io::Result<Conn> {
		match self {
			#[cfg(unix)]
			Endpoint::Unix(path) => std::os::unix::net::UnixStream::connect(path).map(Conn::Unix),
			Endpoint::Tcp(addr) => TcpStream::connect(addr).map(Conn::Tcp),
		}
	}
}

enum Listener {
	#[cfg(unix)]
	Unix(std::os::unix::net::UnixListener),
	Tcp(TcpListener),
}

enum Conn {
	#[cfg(unix)]
	Unix(std::os::unix::net::UnixStream),
	Tcp(TcpStream),
}

impl Conn {
	fn try_clone(&self) -> io::Result<Conn> {
		match self {
			#[cfg(unix)]
			Conn::Unix(stream) => stream.try_clone().map(Conn::Unix),
			Conn::Tcp(stream) => stream.try_clone().map(Conn::Tcp),
		}
	}

	/// A TCP peer must be on the loopback interface; a Unix peer is guarded by the socket's
	/// folder and mode.
	fn peer_allowed(&self) -> bool {
		match self {
			#[cfg(unix)]
			Conn::Unix(_) => true,
			Conn::Tcp(stream) => stream.peer_addr().is_ok_and(|addr| addr.ip().is_loopback()),
		}
	}
}

impl Read for Conn {
	fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		match self {
			#[cfg(unix)]
			Conn::Unix(stream) => stream.read(buf),
			Conn::Tcp(stream) => stream.read(buf),
		}
	}
}

impl Write for Conn {
	fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
		match self {
			#[cfg(unix)]
			Conn::Unix(stream) => stream.write(buf),
			Conn::Tcp(stream) => stream.write(buf),
		}
	}

	fn flush(&mut self) -> io::Result<()> {
		match self {
			#[cfg(unix)]
			Conn::Unix(stream) => stream.flush(),
			Conn::Tcp(stream) => stream.flush(),
		}
	}
}

/// The bind address of the TCP transport: loopback only, any free port. Never configurable.
pub fn loopback_bind() -> SocketAddr {
	SocketAddr::from((Ipv4Addr::LOCALHOST, 0))
}

/// Compares two strings without stopping at the first difference.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
	let (a, b) = (a.as_bytes(), b.as_bytes());
	let mut diff = a.len() ^ b.len();
	for i in 0..a.len().max(b.len()) {
		diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0));
	}
	diff == 0
}

fn new_token() -> io::Result<String> {
	let mut bytes = [0u8; 32];
	getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
	Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The per-user folder the session file and socket live in.
pub fn session_dir() -> PathBuf {
	#[cfg(windows)]
	{
		if let Some(base) = std::env::var_os("LOCALAPPDATA") {
			return PathBuf::from(base).join("lintel-drive");
		}
	}
	#[cfg(not(windows))]
	{
		if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
			return PathBuf::from(runtime).join("lintel-drive");
		}
	}
	let user = std::env::var("USER")
		.or_else(|_| std::env::var("USERNAME"))
		.unwrap_or_else(|_| "user".into());
	std::env::temp_dir().join(format!("lintel-drive-{user}"))
}

fn private_dir(dir: &Path) -> io::Result<()> {
	std::fs::create_dir_all(dir)?;
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
	}
	Ok(())
}

fn write_private(path: &Path, text: &str) -> io::Result<()> {
	let temp = path.with_extension("tmp");
	#[cfg(unix)]
	{
		use std::os::unix::fs::OpenOptionsExt;
		let mut file = std::fs::OpenOptions::new()
			.write(true)
			.create(true)
			.truncate(true)
			.mode(0o600)
			.open(&temp)?;
		file.write_all(text.as_bytes())?;
	}
	#[cfg(not(unix))]
	std::fs::write(&temp, text)?;
	std::fs::rename(&temp, path)
}

/// The time as `2026-12-07T15:04:05Z`.
pub fn iso_now() -> String {
	let secs = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map_or(0, |d| d.as_secs());
	iso_from(secs)
}

fn iso_from(secs: u64) -> String {
	let (days, rest) = (secs / 86_400, secs % 86_400);
	// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
	let z = days as i64 + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z.rem_euclid(146_097);
	let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
	let year = yoe + era * 400;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let day = doy - (153 * mp + 2) / 5 + 1;
	let month = if mp < 10 { mp + 3 } else { mp - 9 };
	let year = if month <= 2 { year + 1 } else { year };
	format!(
		"{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
		rest / 3600,
		rest % 3600 / 60,
		rest % 60
	)
}

/// Starts the server.
///
/// # Errors
///
/// When the folder, socket or session file cannot be made.
pub fn start(options: ServerOptions) -> io::Result<ServerHandle> {
	let dir = options.dir.clone().unwrap_or_else(session_dir);
	private_dir(&dir)?;
	let pid = options.info.pid;
	let token = new_token()?;
	let (listener, endpoint, wake, socket) = bind(options.transport, &dir, pid)?;
	let session_file = dir.join(format!("{pid}.json"));
	let description = json!({
		"protocol": PROTOCOL,
		"pid": pid,
		"app_id": options.info.app_id,
		"title": options.info.title,
		"endpoint": endpoint,
		"token": token,
		"headless": options.info.headless,
		"started": iso_now(),
	});
	write_private(&session_file, &description.to_string())?;
	eprintln!("lintel-drive: listening on {endpoint}, pid {pid}");
	log::push(LogLevel::Info, "drive", format!("listening on {endpoint}"));

	let stopped = Arc::new(AtomicBool::new(false));
	let shared = Arc::new(Shared {
		token: token.clone(),
		forward: options.forward,
		stopped: Arc::clone(&stopped),
		active: AtomicBool::new(false),
		failures: AtomicUsize::new(0),
		wake: Mutex::new(wake.clone()),
	});
	let thread = std::thread::Builder::new()
		.name("lintel-drive".into())
		.spawn(move || accept_loop(&listener, &shared))?;
	Ok(ServerHandle {
		endpoint,
		token,
		session_file,
		stopped,
		wake,
		socket,
		own_dir: options.dir.clone(),
		thread: Some(thread),
	})
}

type Bound = (Listener, String, Endpoint, Option<PathBuf>);

fn bind(transport: Transport, dir: &Path, pid: u32) -> io::Result<Bound> {
	#[cfg(unix)]
	if transport == Transport::Auto {
		use std::os::unix::fs::PermissionsExt;
		let mut path = dir.join(format!("{pid}.sock"));
		// A socket path is limited to about 100 bytes. A longer session folder gets its socket in
		// a private folder of its own under the temporary folder, which the session file names.
		if path.as_os_str().len() >= 100 {
			let own = std::env::temp_dir().join(format!("lintel-drive-{pid}"));
			let _ = std::fs::remove_dir_all(&own);
			std::fs::create_dir(&own)?;
			std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o700))?;
			path = own.join("s.sock");
		}
		let _ = std::fs::remove_file(&path);
		let listener = std::os::unix::net::UnixListener::bind(&path)?;
		std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
		let endpoint = format!("unix:{}", path.display());
		return Ok((
			Listener::Unix(listener),
			endpoint,
			Endpoint::Unix(path.clone()),
			Some(path),
		));
	}
	let _ = (transport, dir, pid);
	let listener = TcpListener::bind(loopback_bind())?;
	let addr = listener.local_addr()?;
	debug_assert!(addr.ip().is_loopback());
	Ok((
		Listener::Tcp(listener),
		format!("tcp:{addr}"),
		Endpoint::Tcp(addr),
		None,
	))
}

struct Shared {
	token: String,
	forward: Forward,
	stopped: Arc<AtomicBool>,
	active: AtomicBool,
	failures: AtomicUsize,
	wake: Mutex<Endpoint>,
}

fn accept_loop(listener: &Listener, shared: &Arc<Shared>) {
	loop {
		let conn = match listener {
			#[cfg(unix)]
			Listener::Unix(listener) => listener.accept().map(|(stream, _)| Conn::Unix(stream)),
			Listener::Tcp(listener) => listener.accept().map(|(stream, _)| Conn::Tcp(stream)),
		};
		if shared.stopped.load(Ordering::SeqCst) {
			return;
		}
		let Ok(mut conn) = conn else {
			continue;
		};
		if !conn.peer_allowed() {
			continue;
		}
		// A client that just left may not have released its slot yet: give it a moment.
		let mut taken = shared.active.swap(true, Ordering::SeqCst);
		for _ in 0..40 {
			if !taken {
				break;
			}
			std::thread::sleep(Duration::from_millis(5));
			taken = shared.active.swap(true, Ordering::SeqCst);
		}
		if taken {
			let line = reply_line(
				&Value::Null,
				Err(DriveError::new(
					ErrorCode::Busy,
					"another client is connected",
				)),
			);
			let _ = writeln!(conn, "{line}");
			continue;
		}
		let shared = Arc::clone(shared);
		let spawned = std::thread::Builder::new()
			.name("lintel-drive-client".into())
			.spawn({
				let shared = Arc::clone(&shared);
				move || {
					serve(conn, &shared);
					shared.active.store(false, Ordering::SeqCst);
				}
			});
		if spawned.is_err() {
			shared.active.store(false, Ordering::SeqCst);
		}
	}
}

/// One line, at most [`MAX_REQUEST_BYTES`] long.
fn read_line(reader: &mut impl BufRead) -> Result<Option<String>, DriveError> {
	let mut line = Vec::new();
	let read = reader
		.take(MAX_REQUEST_BYTES as u64 + 1)
		.read_until(b'\n', &mut line)
		.map_err(|error| DriveError::bad(error.to_string()))?;
	if read == 0 {
		return Ok(None);
	}
	if line.len() > MAX_REQUEST_BYTES {
		return Err(DriveError::new(
			ErrorCode::TooLarge,
			"a request is at most 1 MiB",
		));
	}
	String::from_utf8(line)
		.map(|text| Some(text.trim_end().to_string()))
		.map_err(|_| DriveError::bad("a request is UTF-8 text"))
}

fn serve(conn: Conn, shared: &Shared) {
	let Ok(mut writer) = conn.try_clone() else {
		return;
	};
	let mut reader = BufReader::new(conn);
	let mut authed = false;
	loop {
		let line = match read_line(&mut reader) {
			Ok(Some(line)) if line.is_empty() => continue,
			Ok(Some(line)) => line,
			Ok(None) => return,
			Err(error) => {
				let _ = writeln!(writer, "{}", reply_line(&Value::Null, Err(error)));
				return;
			}
		};
		let envelope: Envelope = match serde_json::from_str(&line) {
			Ok(envelope) => envelope,
			Err(error) => {
				let _ = writeln!(
					writer,
					"{}",
					reply_line(&Value::Null, Err(DriveError::bad(error.to_string())))
				);
				if authed {
					continue;
				}
				return;
			}
		};
		let request = match envelope.request() {
			Ok(request) => request,
			Err(error) => {
				let _ = writeln!(writer, "{}", reply_line(&envelope.id, Err(error)));
				if authed {
					continue;
				}
				return;
			}
		};
		if !authed {
			let Request::Hello { token, client } = &request else {
				let error = DriveError::new(
					ErrorCode::Unauthorised,
					"the first message is `hello` with the token",
				);
				let _ = writeln!(writer, "{}", reply_line(&envelope.id, Err(error)));
				return;
			};
			if !constant_time_eq(token, &shared.token) {
				let failures = shared.failures.fetch_add(1, Ordering::SeqCst) + 1;
				log::push(
					LogLevel::Warn,
					"drive",
					format!("a client sent a wrong token ({failures})"),
				);
				eprintln!(
					"lintel-drive: a client sent a wrong token ({failures} of {MAX_AUTH_FAILURES})"
				);
				let error = DriveError::new(ErrorCode::Unauthorised, "wrong token");
				let _ = writeln!(writer, "{}", reply_line(&envelope.id, Err(error)));
				if failures >= MAX_AUTH_FAILURES {
					shared.stopped.store(true, Ordering::SeqCst);
					if let Ok(wake) = shared.wake.lock() {
						let _ = wake.connect();
					}
				}
				return;
			}
			authed = true;
			log::push(
				LogLevel::Info,
				"drive",
				format!("client connected: {client}"),
			);
		}
		let ends = matches!(request, Request::Bye { .. });
		let timeout = wait_for_ui(&request);
		let (reply, answer) = mpsc::channel();
		let result = if (shared.forward)(Job { request, reply }) {
			match answer.recv_timeout(timeout) {
				Ok(result) => result,
				Err(RecvTimeoutError::Timeout) => Err(DriveError::new(
					ErrorCode::Timeout,
					"the app's UI thread did not answer in time",
				)),
				Err(RecvTimeoutError::Disconnected) => Err(DriveError::new(
					ErrorCode::Quitting,
					"the app is shutting down",
				)),
			}
		} else {
			Err(DriveError::new(
				ErrorCode::Quitting,
				"the app is shutting down",
			))
		};
		let mut text = reply_line(&envelope.id, result);
		if text.len() > MAX_RESPONSE_BYTES {
			text = reply_line(
				&envelope.id,
				Err(DriveError::new(
					ErrorCode::TooLarge,
					"the answer is over 64 MiB",
				)),
			);
		}
		if writeln!(writer, "{text}").is_err() || writer.flush().is_err() || ends {
			return;
		}
	}
}

/// How long to wait for the UI thread: a little longer than the request's own limit.
fn wait_for_ui(request: &Request) -> Duration {
	let own = match request {
		Request::WaitFor { timeout_ms, .. } => timeout_ms.unwrap_or(5000),
		Request::Batch(params) => params.timeout_ms.unwrap_or(crate::batch::DEFAULT_BATCH_MS),
		_ => 0,
	};
	UI_TIMEOUT.max(Duration::from_millis(own) + Duration::from_secs(10))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn info() -> SessionInfo {
		SessionInfo {
			app_id: "hq.liminal.Test".into(),
			title: "Test".into(),
			headless: true,
			pid: std::process::id(),
		}
	}

	fn echo() -> Forward {
		Arc::new(|job: Job| {
			let method =
				serde_json::to_value(&job.request).map_or(Value::Null, |v| v["method"].clone());
			job.reply.send(Ok(json!({"echo": method}))).is_ok()
		})
	}

	fn temp(name: &str) -> PathBuf {
		let dir =
			std::env::temp_dir().join(format!("lintel-drive-test-{name}-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		dir
	}

	fn server(name: &str, transport: Transport) -> ServerHandle {
		start(ServerOptions {
			info: info(),
			forward: echo(),
			transport,
			dir: Some(temp(name)),
		})
		.expect("starts")
	}

	struct Client {
		reader: BufReader<Conn>,
		writer: Conn,
	}

	impl Client {
		fn connect(handle: &ServerHandle) -> Client {
			let conn = match handle.endpoint.split_once(':').expect("endpoint") {
				#[cfg(unix)]
				("unix", path) => Conn::Unix(std::os::unix::net::UnixStream::connect(path).expect("connects")),
				(_, addr) => Conn::Tcp(TcpStream::connect(addr).expect("connects")),
			};
			Client {
				writer: conn.try_clone().expect("clone"),
				reader: BufReader::new(conn),
			}
		}

		fn call(&mut self, line: &str) -> Value {
			writeln!(self.writer, "{line}").expect("writes");
			self.read()
		}

		fn read(&mut self) -> Value {
			let mut text = String::new();
			self.reader.read_line(&mut text).expect("reads");
			serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}: {text:?}"))
		}

		fn hello(&mut self, token: &str) -> Value {
			self.call(&format!(
				r#"{{"id":1,"method":"hello","params":{{"token":"{token}","client":"test"}}}}"#
			))
		}
	}

	#[test]
	fn the_server_serves_a_client_over_loopback_tcp() {
		let handle = server("tcp", Transport::Tcp);
		assert!(
			handle.endpoint.starts_with("tcp:127.0.0.1:"),
			"{}",
			handle.endpoint
		);
		let mut client = Client::connect(&handle);
		let hello = client.hello(&handle.token);
		assert_eq!(hello["result"]["echo"], "hello");
		let windows = client.call(r#"{"id":2,"method":"windows"}"#);
		assert_eq!(windows["id"], 2);
		assert_eq!(windows["result"]["echo"], "windows");
	}

	#[cfg(unix)]
	#[test]
	fn the_unix_socket_and_session_file_are_private() {
		use std::os::unix::fs::PermissionsExt;
		let handle = server("unix", Transport::Auto);
		assert!(handle.endpoint.starts_with("unix:"), "{}", handle.endpoint);
		let mode = |path: &Path| {
			std::fs::metadata(path)
				.expect("metadata")
				.permissions()
				.mode() & 0o777
		};
		assert_eq!(mode(&handle.session_file), 0o600);
		assert_eq!(mode(handle.session_file.parent().expect("dir")), 0o700);
		assert_eq!(
			mode(Path::new(
				handle.endpoint.strip_prefix("unix:").expect("path")
			)),
			0o600
		);
		let session: Value =
			serde_json::from_str(&std::fs::read_to_string(&handle.session_file).expect("file"))
				.expect("json");
		assert_eq!(session["protocol"], PROTOCOL);
		assert_eq!(session["token"], handle.token.as_str());
		assert_eq!(session["token"].as_str().expect("token").len(), 64);
		let mut client = Client::connect(&handle);
		assert_eq!(client.hello(&handle.token)["result"]["echo"], "hello");
		let path = handle.session_file.clone();
		let socket = PathBuf::from(handle.endpoint.strip_prefix("unix:").expect("path"));
		drop(handle);
		assert!(
			!path.exists() && !socket.exists(),
			"files are removed on stop"
		);
	}

	#[test]
	fn the_first_message_must_be_hello_with_the_right_token() {
		let handle = server("auth", Transport::Tcp);
		let mut client = Client::connect(&handle);
		let first = client.call(r#"{"id":1,"method":"windows"}"#);
		assert_eq!(first["error"]["code"], "unauthorised");
		let mut client = Client::connect(&handle);
		let wrong = client.hello("not-the-token");
		assert_eq!(wrong["error"]["code"], "unauthorised");
		// The connection is closed after a refusal.
		let mut rest = String::new();
		assert_eq!(client.reader.read_line(&mut rest).expect("reads"), 0);
	}

	#[test]
	fn three_wrong_tokens_stop_the_server() {
		let handle = server("lockout", Transport::Tcp);
		for _ in 0..MAX_AUTH_FAILURES {
			let mut client = Client::connect(&handle);
			assert_eq!(client.hello("wrong")["error"]["code"], "unauthorised");
		}
		for _ in 0..50 {
			if handle.is_stopped() {
				break;
			}
			std::thread::sleep(Duration::from_millis(20));
		}
		assert!(handle.is_stopped());
	}

	#[test]
	fn a_second_client_is_told_the_server_is_busy() {
		let handle = server("busy", Transport::Tcp);
		let mut first = Client::connect(&handle);
		assert_eq!(first.hello(&handle.token)["result"]["echo"], "hello");
		let mut second = Client::connect(&handle);
		assert_eq!(second.read()["error"]["code"], "busy");
		// The first still works, and a new client gets in once it leaves.
		assert_eq!(
			first.call(r#"{"id":3,"method":"windows"}"#)["result"]["echo"],
			"windows"
		);
		assert_eq!(
			first.call(r#"{"id":4,"method":"bye"}"#)["result"]["echo"],
			"bye"
		);
		let mut third = None;
		for _ in 0..50 {
			let mut client = Client::connect(&handle);
			let reply = client.hello(&handle.token);
			if reply["result"].is_object() {
				third = Some(client);
				break;
			}
			std::thread::sleep(Duration::from_millis(20));
		}
		assert!(
			third.is_some(),
			"a client can connect after the first said bye"
		);
	}

	#[test]
	fn an_oversized_request_is_refused() {
		let handle = server("big", Transport::Tcp);
		let mut client = Client::connect(&handle);
		client.hello(&handle.token);
		let big = format!(
			r#"{{"id":9,"method":"find","params":{{"selector":{{"name":"{}"}}}}}}"#,
			"x".repeat(MAX_REQUEST_BYTES)
		);
		writeln!(client.writer, "{big}").expect("writes");
		assert_eq!(client.read()["error"]["code"], "too_large");
	}

	#[test]
	fn malformed_json_and_unknown_methods_are_bad_requests() {
		let handle = server("bad", Transport::Tcp);
		let mut client = Client::connect(&handle);
		client.hello(&handle.token);
		assert_eq!(client.call("not json")["error"]["code"], "bad_request");
		assert_eq!(
			client.call(r#"{"id":5,"method":"execute_js","params":{"code":"1"}}"#)["error"]["code"],
			"bad_request"
		);
		assert_eq!(
			client.call(r#"{"id":6,"method":"windows"}"#)["result"]["echo"],
			"windows"
		);
	}

	#[test]
	fn a_gone_ui_thread_answers_quitting() {
		let handle = start(ServerOptions {
			info: info(),
			forward: Arc::new(|_| false),
			transport: Transport::Tcp,
			dir: Some(temp("gone")),
		})
		.expect("starts");
		let mut client = Client::connect(&handle);
		let reply = client.hello(&handle.token);
		assert_eq!(reply["error"]["code"], "quitting");
	}

	#[test]
	fn the_tcp_transport_only_ever_binds_loopback() {
		let addr = loopback_bind();
		assert!(addr.ip().is_loopback());
		assert!(!addr.ip().is_unspecified());
		assert_eq!(addr.port(), 0);
	}

	#[test]
	fn tokens_compare_in_constant_time_and_are_random() {
		assert!(constant_time_eq("abc", "abc"));
		assert!(!constant_time_eq("abc", "abd"));
		assert!(!constant_time_eq("abc", "abcd"));
		assert_ne!(new_token().expect("token"), new_token().expect("token"));
	}

	#[test]
	fn timestamps_are_iso_8601() {
		assert_eq!(iso_from(0), "1970-01-01T00:00:00Z");
		assert_eq!(iso_from(1_796_655_845), "2026-12-07T15:04:05Z");
	}
}

// A client of the drive protocol: one connection, one request at a time.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The drive protocol's client side: connects to a session's endpoint, authenticates with the
//! token and exchanges one JSON line per request. It knows the wire format and nothing else about
//! Lintel.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{Value, json};

/// A failure the drive server reported, or a broken connection.
#[derive(Debug)]
pub struct CallError {
	/// The protocol's error code, or `connection`.
	pub code: String,
	/// What happened.
	pub message: String,
	/// The server's detail (candidates, matches).
	pub data: Value,
}

impl CallError {
	fn connection(message: impl Into<String>) -> CallError {
		CallError {
			code: "connection".into(),
			message: message.into(),
			data: Value::Null,
		}
	}
}

enum Stream {
	#[cfg(unix)]
	Unix(std::os::unix::net::UnixStream),
	Tcp(TcpStream),
}

impl Stream {
	fn clone_stream(&self) -> std::io::Result<Stream> {
		Ok(match self {
			#[cfg(unix)]
			Stream::Unix(stream) => Stream::Unix(stream.try_clone()?),
			Stream::Tcp(stream) => Stream::Tcp(stream.try_clone()?),
		})
	}

	fn set_read_timeout(&self, timeout: Duration) -> std::io::Result<()> {
		match self {
			#[cfg(unix)]
			Stream::Unix(stream) => stream.set_read_timeout(Some(timeout)),
			Stream::Tcp(stream) => stream.set_read_timeout(Some(timeout)),
		}
	}
}

impl std::io::Read for Stream {
	fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
		match self {
			#[cfg(unix)]
			Stream::Unix(stream) => stream.read(buf),
			Stream::Tcp(stream) => stream.read(buf),
		}
	}
}

impl std::io::Write for Stream {
	fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
		match self {
			#[cfg(unix)]
			Stream::Unix(stream) => stream.write(buf),
			Stream::Tcp(stream) => stream.write(buf),
		}
	}

	fn flush(&mut self) -> std::io::Result<()> {
		match self {
			#[cfg(unix)]
			Stream::Unix(stream) => stream.flush(),
			Stream::Tcp(stream) => stream.flush(),
		}
	}
}

/// A connected, authenticated session.
pub struct Client {
	reader: BufReader<Stream>,
	writer: Stream,
	next: u64,
	/// The `hello` reply: protocol, app, pid, windows.
	pub hello: Value,
}

impl Client {
	/// Connects to `endpoint` (`unix:/path` or `tcp:127.0.0.1:port`) and says `hello`.
	///
	/// # Errors
	///
	/// A [`CallError`] when the endpoint is not reachable or the token is refused. A `tcp:`
	/// endpoint must be a loopback address.
	pub fn connect(endpoint: &str, token: &str) -> Result<Client, CallError> {
		let stream = if let Some(path) = endpoint.strip_prefix("unix:") {
			#[cfg(unix)]
			{
				Stream::Unix(
					std::os::unix::net::UnixStream::connect(path)
						.map_err(|error| CallError::connection(format!("{path}: {error}")))?,
				)
			}
			#[cfg(not(unix))]
			{
				let _ = path;
				return Err(CallError::connection("unix sockets are not available here"));
			}
		} else if let Some(address) = endpoint.strip_prefix("tcp:") {
			let address: SocketAddr = address
				.parse()
				.map_err(|_| CallError::connection(format!("{address}: not an address")))?;
			if address.ip() != Ipv4Addr::LOCALHOST {
				return Err(CallError::connection(
					"only 127.0.0.1 may be driven; the interface is local only",
				));
			}
			Stream::Tcp(
				TcpStream::connect_timeout(&address, Duration::from_secs(5))
					.map_err(|error| CallError::connection(format!("{address}: {error}")))?,
			)
		} else {
			return Err(CallError::connection(format!(
				"{endpoint}: an endpoint starts with unix: or tcp:"
			)));
		};
		let writer = stream
			.clone_stream()
			.map_err(|error| CallError::connection(error.to_string()))?;
		let mut client = Client {
			reader: BufReader::new(stream),
			writer,
			next: 0,
			hello: Value::Null,
		};
		client.hello = client.call(
			"hello",
			json!({"token": token, "client": "lintel-mcp"}),
			Duration::from_secs(10),
		)?;
		Ok(client)
	}

	/// Sends one request and waits at most `timeout` for its answer.
	///
	/// # Errors
	///
	/// The server's error, or a `connection` error when the line cannot be written or read. After
	/// a connection error the client is not usable: the answer may still arrive out of step.
	pub fn call(
		&mut self,
		method: &str,
		params: Value,
		timeout: Duration,
	) -> Result<Value, CallError> {
		self.next += 1;
		let id = self.next;
		let line = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
		writeln!(self.writer, "{line}")
			.and_then(|()| self.writer.flush())
			.map_err(|error| CallError::connection(format!("sending {method}: {error}")))?;
		self.reader
			.get_ref()
			.set_read_timeout(timeout)
			.map_err(|error| CallError::connection(error.to_string()))?;
		let mut text = String::new();
		match self.reader.read_line(&mut text) {
			Ok(0) => return Err(CallError::connection("the app closed the connection")),
			Ok(_) => {}
			Err(error) => {
				return Err(CallError::connection(format!(
					"waiting for {method}: {error}"
				)));
			}
		}
		let reply: Value = serde_json::from_str(&text)
			.map_err(|error| CallError::connection(format!("a reply that is not JSON: {error}")))?;
		if reply["id"] != json!(id) {
			return Err(CallError::connection("a reply for another request"));
		}
		if let Some(error) = reply.get("error").filter(|error| !error.is_null()) {
			return Err(CallError {
				code: error["code"].as_str().unwrap_or("error").to_string(),
				message: error["message"].as_str().unwrap_or("").to_string(),
				data: error.get("data").cloned().unwrap_or(Value::Null),
			});
		}
		Ok(reply["result"].clone())
	}
}

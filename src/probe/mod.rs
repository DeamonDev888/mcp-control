//! Sondes MCP (stdio, HTTP, SSH), process locaux et découverte des pairs.

use crate::types::ToolInfo;
use serde_json::{json, Value};
use std::io::{BufRead, Read, Write};
use std::net::{SocketAddr, TcpStream};
#[cfg_attr(not(windows), allow(unused_imports))] // Stdio : chemins cfg(windows)
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod command;
mod detect;
mod host;
mod http;
mod http_probe;
mod model;
mod net;
mod peers;
mod port_owner;
mod process;
mod ssh;
mod ssh_config;
mod ssh_lifecycle;
mod ssh_ops;
mod ssh_probe;
mod stdio;
mod stdio_probe;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod win_tables;

pub use command::*;
pub use detect::*;
pub use host::*;
pub use http::*;
pub use http_probe::*;
pub use model::*;
pub use net::*;
pub use peers::*;
pub use port_owner::*;
pub use process::*;
pub use ssh::*;
pub use ssh_config::*;
pub use ssh_lifecycle::*;
pub use ssh_ops::*;
pub use ssh_probe::*;
pub use stdio::*;
pub use stdio_probe::*;

//! Private, synchronous parent/child pipe. Never exposed on the TCP endpoint.
//! Only one outstanding call; stdin replies provide backpressure and pacing.
use std::io::{self, Read, Write};

pub const VIEW: u8 = 1;
pub const PATCH: u8 = 2;
pub const LOG: u8 = 3;
pub const WAIT: u8 = 4;
pub const START: u8 = 5;
pub const OK: u8 = 6;
pub const ERROR: u8 = 7;
// One full RGB565 surface plus the headers of up to four disjoint windows.
const LIMIT: usize = 4 * 8 + 1024 * 1024 * 2;

pub fn write(mut out: impl Write, tag: u8, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > LIMIT {
        return Err(io::Error::other("desktop packet too large"));
    }
    out.write_all(&[tag])?;
    out.write_all(&(bytes.len() as u32).to_le_bytes())?;
    out.write_all(bytes)?;
    out.flush()
}

pub fn read(mut input: impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut header = [0; 5];
    input.read_exact(&mut header)?;
    let len = u32::from_le_bytes(header[1..].try_into().unwrap()) as usize;
    if len > LIMIT {
        return Err(io::Error::other("desktop packet too large"));
    }
    let mut bytes = vec![0; len];
    input.read_exact(&mut bytes)?;
    Ok((header[0], bytes))
}

pub const TOUCH: u8 = 8;
pub const MEMORY: u8 = 9;
pub const CLOSED: u8 = 10;
pub const SERVICE: u8 = 11;

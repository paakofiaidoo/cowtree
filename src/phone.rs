//! The camera of a phone for one chat. The page answers this computer only, so the phone gets an address of its own on the WiFi:
//! a random link that takes pictures for one chat, reads nothing of the hub, and ends by itself.
use crate::hub::{self, Res, refused};
use qrcodegen::{QrCode, QrCodeEcc};
use serde_json::{Value, json};
use std::net::{Ipv4Addr, TcpListener, UdpSocket};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A code that nobody scans ends soon; a phone that opened the page keeps it for a working day.
const UNSEEN: f64 = 600.0;
const OPEN: f64 = 8.0 * 3600.0;
pub const MAX_PHOTOS: u32 = 500;
pub const MAX_NOTE: usize = 200;

pub struct Link {
    pub key: String,
    pub room: String,
    ip: Ipv4Addr,
    url: String,
    until: f64,
    seen: bool,
    pub sent: u32,
}

/// Where the phone comes in.
pub struct Door {
    pub listener: TcpListener,
    pub ip: Ipv4Addr,
    pub key: String,
}

static LINK: Mutex<Option<Link>> = Mutex::new(None);

/// The link that counts now; one that is over is gone.
pub fn link() -> MutexGuard<'static, Option<Link>> {
    let mut l = LINK.lock().unwrap_or_else(PoisonError::into_inner);
    if l.as_ref().is_some_and(|l| hub::now() > l.until) { *l = None }
    l
}

pub fn live(key: &str) -> bool {
    link().as_ref().is_some_and(|l| l.key == key)
}

/// The phone opened the page.
pub fn seen() -> bool {
    match link().as_mut() {
        Some(l) if !l.seen => {
            (l.seen, l.until) = (true, hub::now() + OPEN);
            true
        }
        _ => false,
    }
}

/// What the page shows. The address stays out, so it stands nowhere but in the code.
pub fn state() -> Option<Value> {
    link().as_ref().map(|l| json!({"room": l.room, "seen": l.seen, "sent": l.sent}))
}

/// The address of this computer in the network at home or at work, never one that the internet can reach.
fn address() -> Res<Ipv4Addr> {
    if let Some(ip) = std::env::var("COWTREE_PHONE_HOST").ok().and_then(|v| v.parse().ok()) { return Ok(ip) }
    let all = addresses();
    // It sends nothing: it only asks which address the computer would use.
    let usual = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|s| s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).and_then(|()| s.local_addr())).ok();
    let found = all.iter().find(|a| usual.is_some_and(|u| u.ip() == **a)).or(all.first()).copied();
    found.map_or_else(|| refused("this computer is not on a WiFi or home network"), Ok)
}

fn addresses() -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    let mut first: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills a list that stays valid until freeifaddrs; every pointer is checked before it is read.
    unsafe {
        if libc::getifaddrs(&raw mut first) != 0 { return out }
        let mut at = first;
        while let Some(i) = at.as_ref() {
            at = i.ifa_next;
            let flags = i.ifa_flags.cast_signed();
            // A tunnel is point to point: a phone on the WiFi cannot reach it.
            if flags & libc::IFF_UP == 0 || flags & (libc::IFF_LOOPBACK | libc::IFF_POINTOPOINT) != 0 || i.ifa_addr.is_null() { continue }
            if i32::from((*i.ifa_addr).sa_family) != libc::AF_INET { continue }
            let ip = Ipv4Addr::from(u32::from_be(i.ifa_addr.cast::<libc::sockaddr_in>().read_unaligned().sin_addr.s_addr));
            if ip.is_private() { out.push(ip) }
        }
        libc::freeifaddrs(first);
    }
    out
}

fn code(url: &str) -> Res<Value> {
    let Ok(qr) = QrCode::encode_text(url, QrCodeEcc::Medium) else { return refused("the code could not be made") };
    let n = qr.size();
    let dark = (0..n).flat_map(|y| (0..n).map(move |x| (x, y))).filter(|(x, y)| qr.get_module(*x, *y));
    Ok(json!({"url": url, "size": n, "path": dark.map(|(x, y)| format!("M{x} {y}h1v1h-1z")).collect::<String>()}))
}

/// Opens the link of a chat, or shows the code of the one that is open. The listener is there only for a new one.
pub fn open(room: &str) -> Res<(Value, Option<Door>)> {
    let ip = address()?;
    let mut l = link();
    if let Some(old) = l.as_ref().filter(|l| l.room == room && l.ip == ip) { return Ok((code(&old.url)?, None)) }
    let listener = TcpListener::bind((ip, 0))?;
    listener.set_nonblocking(true)?;
    let key = hub::token_urlsafe(18);
    let url = format!("http://{ip}:{}/{key}", listener.local_addr()?.port());
    let shown = code(&url)?;
    *l = Some(Link { key: key.clone(), room: room.into(), ip, url, until: hub::now() + UNSEEN, seen: false, sent: 0 });
    Ok((shown, Some(Door { listener, ip, key })))
}

pub fn stop() {
    *link() = None;
}

/// A picture by its bytes: nothing else comes in from the network.
pub fn is_photo(data: &[u8]) -> bool {
    data.starts_with(b"\xff\xd8\xff") || data.starts_with(b"\x89PNG\r\n\x1a\n") || data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP")
}

pub fn page(name: &str, nonce: &str) -> String {
    let safe: String = name.chars().map(|c| match c { '<' => "&lt;".into(), '>' => "&gt;".into(), '&' => "&amp;".into(), '"' => "&quot;".into(), c => c.to_string() }).collect();
    include_str!("../lib/phone.html").replace("{{nonce}}", nonce).replace("{{limit}}", &crate::files::MAX_FILE.to_string()).replace("{{name}}", &safe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_only() {
        assert!(is_photo(b"\xff\xd8\xff\xe0rest"));
        assert!(!is_photo(b"<html>") && !is_photo(b"") && !is_photo(b"RIFF1234WAVE"));
    }

    #[test]
    fn names_are_text() {
        assert!(page("<script>", "n").contains("Photos to &lt;script&gt;"));
    }
}

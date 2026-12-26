//! Native Windows Winsock2 Bluetooth Classic RFCOMM (`AF_BTH` / `BTHPROTO_RFCOMM`) transport.
//! Verified live on SteelSeries Arctis Nova 7 Gen 2 without disturbing A2DP/HFP audio.

use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};
use tokio::sync::mpsc;
use tracing::{debug, trace, warn};

const AF_BTH: i32 = 32;
const BTHPROTO_RFCOMM: i32 = 3;

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct SockAddrBth {
    address_family: u16,
    bt_addr: u64,
    service_class_id: windows::core::GUID,
    port: u32,
}

static WSA_INIT: Once = Once::new();

fn ensure_wsa() {
    #[cfg(windows)]
    WSA_INIT.call_once(|| unsafe {
        use windows::Win32::Networking::WinSock::{WSAStartup, WSADATA};
        let mut data = WSADATA::default();
        let _ = WSAStartup(0x0202, &mut data);
    });
}

fn parse_guid(uuid_str: &str) -> Result<windows::core::GUID> {
    let hex: String = uuid_str.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 32 {
        return Err(anyhow!("invalid UUID: {uuid_str}"));
    }
    let data1 = u32::from_str_radix(&hex[0..8], 16)?;
    let data2 = u16::from_str_radix(&hex[8..12], 16)?;
    let data3 = u16::from_str_radix(&hex[12..16], 16)?;
    let mut data4 = [0u8; 8];
    for i in 0..8 {
        data4[i] = u8::from_str_radix(&hex[16 + i * 2..18 + i * 2], 16)?;
    }
    Ok(windows::core::GUID::from_values(data1, data2, data3, data4))
}

pub struct RfcommConnection {
    #[cfg(windows)]
    socket: Arc<Mutex<Option<windows::Win32::Networking::WinSock::SOCKET>>>,
    closed: Arc<AtomicBool>,
}

impl RfcommConnection {
    /// Connect to a Classic Bluetooth RFCOMM service UUID on `bt_addr`.
    /// Returns the connection handle and an unbounded channel receiving incoming byte chunks.
    pub fn connect(
        bt_addr: u64,
        service_uuid: &str,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Vec<u8>>)> {
        #[cfg(windows)]
        {
            use windows::Win32::Networking::WinSock::{
                closesocket, connect, recv, setsockopt, socket, INVALID_SOCKET, SOCKADDR,
                SOCK_STREAM, SOL_SOCKET, SO_RCVTIMEO, SO_SNDTIMEO, WSAGetLastError,
            };

            ensure_wsa();
            let guid = parse_guid(service_uuid)?;

            let sock = unsafe { socket(AF_BTH, SOCK_STREAM, BTHPROTO_RFCOMM) }
                .map_err(|e| anyhow!("AF_BTH socket() failed: {e}"))?;
            if sock == INVALID_SOCKET {
                let err = unsafe { WSAGetLastError().0 };
                return Err(anyhow!("AF_BTH socket() returned INVALID_SOCKET: WSAError={err}"));
            }

            let send_timeout_ms: i32 = 3000;
            let recv_timeout_ms: i32 = 250; // short poll timeout so reader thread exits cleanly on close
            unsafe {
                let _ = setsockopt(
                    sock,
                    SOL_SOCKET,
                    SO_SNDTIMEO,
                    Some(&send_timeout_ms.to_ne_bytes()),
                );
                let _ = setsockopt(
                    sock,
                    SOL_SOCKET,
                    SO_RCVTIMEO,
                    Some(&recv_timeout_ms.to_ne_bytes()),
                );
            }

            let sa = SockAddrBth {
                address_family: AF_BTH as u16,
                bt_addr,
                service_class_id: guid,
                port: 0,
            };

            let rc = unsafe {
                connect(
                    sock,
                    (&sa as *const SockAddrBth) as *const SOCKADDR,
                    std::mem::size_of::<SockAddrBth>() as i32,
                )
            };
            if rc != 0 {
                let err = unsafe { WSAGetLastError().0 };
                unsafe {
                    let _ = closesocket(sock);
                }
                return Err(anyhow!(
                    "RFCOMM connect({service_uuid}) to {:012X} failed: WSAError={err}",
                    bt_addr
                ));
            }

            debug!("RFCOMM connected to {:012X} ({service_uuid})", bt_addr);

            let (tx, rx) = mpsc::unbounded_channel();
            let closed = Arc::new(AtomicBool::new(false));
            let closed_reader = closed.clone();
            let sock_arc = Arc::new(Mutex::new(Some(sock)));

            // Spawn dedicated blocking reader thread
            std::thread::Builder::new()
                .name(format!("rfcomm-rx-{bt_addr:012X}"))
                .spawn(move || {
                    let mut buf = [0u8; 1024];
                    while !closed_reader.load(Ordering::Relaxed) {
                        let n = unsafe { recv(sock, &mut buf, Default::default()) };
                        if n > 0 {
                            let chunk = buf[..n as usize].to_vec();
                            trace!("RFCOMM RX ({n}B): {:02X?}", &chunk);
                            if tx.send(chunk).is_err() {
                                break;
                            }
                        } else if n == 0 {
                            debug!("RFCOMM peer closed connection");
                            break;
                        } else {
                            let err = unsafe { WSAGetLastError().0 };
                            if err == 10060 {
                                // WSAETIMEDOUT — normal poll tick
                                continue;
                            }
                            if !closed_reader.load(Ordering::Relaxed) {
                                warn!("RFCOMM recv error: WSAError={err}");
                            }
                            break;
                        }
                    }
                    closed_reader.store(true, Ordering::Relaxed);
                })?;

            Ok((
                Self {
                    socket: sock_arc,
                    closed,
                },
                rx,
            ))
        }
        #[cfg(not(windows))]
        {
            let _ = (bt_addr, service_uuid);
            Err(anyhow!("RFCOMM only supported on Windows"))
        }
    }

    pub fn send(&self, data: &[u8]) -> Result<()> {
        #[cfg(windows)]
        {
            use windows::Win32::Networking::WinSock::{send, WSAGetLastError};
            let guard = self.socket.lock();
            let Some(sock) = *guard else {
                return Err(anyhow!("RFCOMM socket closed"));
            };
            trace!("RFCOMM TX ({}B): {:02X?}", data.len(), data);
            let mut offset = 0;
            while offset < data.len() {
                let n = unsafe { send(sock, &data[offset..], Default::default()) };
                if n <= 0 {
                    let err = unsafe { WSAGetLastError().0 };
                    return Err(anyhow!("RFCOMM send failed: WSAError={err}"));
                }
                offset += n as usize;
            }
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = data;
            Err(anyhow!("RFCOMM only supported on Windows"))
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        #[cfg(windows)]
        {
            use windows::Win32::Networking::WinSock::{closesocket, shutdown, SD_BOTH};
            let mut guard = self.socket.lock();
            if let Some(sock) = guard.take() {
                unsafe {
                    let _ = shutdown(sock, SD_BOTH);
                    let _ = closesocket(sock);
                }
            }
        }
    }
}

impl Drop for RfcommConnection {
    fn drop(&mut self) {
        self.close();
    }
}

//! Background messaging host: discovery, TCP listener, message receiving & sending.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use noriba_messaging::crypto::{compute_project_hash, derive_master_key};
use noriba_messaging::discovery::{DiscoveredPeer, DiscoveryService};
use noriba_messaging::net::{bind_dynamic_listener, send_message, server_handshake};
use noriba_messaging::protocol::{MessagePayload, WIRE_VERSION, read_encrypted_frame};

use crate::state::ids::TerminalId;

/// Terminal messaging status information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalMessagingInfo {
    pub role: String,
    pub desc: Option<String>,
    pub auto_enter: bool,
    pub mdns_instance: Option<String>,
}

/// Incoming message destined for a terminal.
#[derive(Debug, Clone)]
pub struct IncomingMessage {
    pub target_id: Option<String>,
    pub target_role: Option<String>,
    pub content: String,
    pub no_enter: bool,
    pub sender_host: String,
}

pub struct MessagingHost {
    project_name: String,
    passcode: String,
    master_key: [u8; 32],
    project_hash: String,
    discovery: Arc<DiscoveryService>,
    listener_port: u16,
    shutdown: Arc<AtomicBool>,
    listener_thread: Option<JoinHandle<()>>,
    incoming_queue: Arc<Mutex<Vec<IncomingMessage>>>,
    pub(crate) terminals: HashMap<TerminalId, TerminalMessagingInfo>,
}

impl MessagingHost {
    pub fn new(project_name: &str, passcode: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let master_key = derive_master_key(passcode, project_name);
        let project_hash = compute_project_hash(passcode, project_name);
        let discovery = Arc::new(DiscoveryService::new()?);
        let (listener, listener_port) = bind_dynamic_listener()?;
        listener.set_nonblocking(true)?;

        let shutdown = Arc::new(AtomicBool::new(false));
        let incoming_queue = Arc::new(Mutex::new(Vec::new()));

        let shutdown_clone = shutdown.clone();
        let queue_clone = incoming_queue.clone();
        let master_key_clone = master_key;

        let listener_thread = thread::spawn(move || {
            while !shutdown_clone.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

                        match server_handshake(&mut stream, &master_key_clone) {
                            Ok(session_key) => {
                                if let Ok(payload) = read_encrypted_frame(&mut stream, &session_key)
                                    && let Ok(mut q) = queue_clone.lock()
                                {
                                    q.push(IncomingMessage {
                                        target_id: payload.target_id,
                                        target_role: payload.target_role,
                                        content: payload.content,
                                        no_enter: payload.no_enter,
                                        sender_host: payload.sender_host,
                                    });
                                }
                            }
                            Err(e) => {
                                tracing::debug!("messaging handshake rejected: {e}");
                            }
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });

        Ok(Self {
            project_name: project_name.to_string(),
            passcode: passcode.to_string(),
            master_key,
            project_hash,
            discovery,
            listener_port,
            shutdown,
            listener_thread: Some(listener_thread),
            incoming_queue,
            terminals: HashMap::new(),
        })
    }

    pub fn project_name(&self) -> &str {
        &self.project_name
    }

    pub fn passcode(&self) -> &str {
        &self.passcode
    }

    pub fn get_info(&self, tid: TerminalId) -> Option<&TerminalMessagingInfo> {
        self.terminals.get(&tid)
    }

    pub fn join(
        &mut self,
        tid: TerminalId,
        role: &str,
        desc: Option<&str>,
        auto_enter: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // If already registered, unregister first
        if let Some(existing) = self.terminals.get(&tid)
            && let Some(inst) = &existing.mdns_instance
        {
            let _ = self.discovery.unregister(inst);
        }

        let hostname = gethostname();
        let short_id = tid.into_uuid().to_string();
        let instance = self.discovery.register_terminal(
            &self.project_hash,
            &short_id,
            role,
            &hostname,
            desc,
            self.listener_port,
        )?;

        self.terminals.insert(
            tid,
            TerminalMessagingInfo {
                role: role.to_string(),
                desc: desc.map(|s| s.to_string()),
                auto_enter,
                mdns_instance: Some(instance),
            },
        );

        Ok(())
    }

    pub fn leave(&mut self, tid: TerminalId) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(info) = self.terminals.remove(&tid)
            && let Some(inst) = &info.mdns_instance
        {
            let _ = self.discovery.unregister(inst);
        }
        Ok(())
    }

    pub fn browse_peers(
        &self,
        timeout: Duration,
    ) -> Result<Vec<DiscoveredPeer>, Box<dyn std::error::Error>> {
        self.discovery.browse_peers(&self.project_hash, timeout)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn send(
        &self,
        sender_term: Option<&str>,
        target_id: Option<&str>,
        target_role: Option<&str>,
        message: &str,
        no_enter: bool,
        all: bool,
        wait_secs: Option<u64>,
    ) -> Result<usize, Box<dyn std::error::Error>> {
        let timeout = Duration::from_secs(wait_secs.unwrap_or(2).max(1));
        let peers = self.browse_peers(timeout)?;
        let hostname = gethostname();

        let mut targets = Vec::new();
        for p in peers {
            let id_matches = match target_id {
                Some(id) => p.terminal_id.eq_ignore_ascii_case(id) || p.instance_name.contains(id),
                None => true,
            };
            let role_matches = match target_role {
                Some(r) => p.role.eq_ignore_ascii_case(r),
                None => true,
            };

            let matched =
                (target_id.is_some() && id_matches) || (target_role.is_some() && role_matches);
            if matched {
                targets.push(p);
                if !all {
                    break;
                }
            }
        }

        if targets.is_empty() {
            return Err("no matching destination terminals found".into());
        }

        let mut sent_count = 0;
        for t in targets {
            let payload = MessagePayload {
                v: WIRE_VERSION,
                sender_host: hostname.clone(),
                sender_term: sender_term.map(|s| s.to_string()),
                target_id: target_id.map(|s| s.to_string()),
                target_role: target_role.map(|s| s.to_string()),
                content: message.to_string(),
                no_enter,
            };

            // Prefer IPv4
            let addr = t
                .addresses
                .iter()
                .find(|a| a.is_ipv4())
                .or_else(|| t.addresses.first());

            if let Some(ip) = addr {
                let socket_addr = SocketAddr::new(*ip, t.port);
                if send_message(
                    socket_addr,
                    &self.master_key,
                    &payload,
                    Duration::from_secs(3),
                )
                .is_ok()
                {
                    sent_count += 1;
                }
            }
        }

        if sent_count == 0 {
            return Err("failed to deliver message to target terminals".into());
        }

        Ok(sent_count)
    }

    pub fn drain_incoming(&self) -> Vec<IncomingMessage> {
        if let Ok(mut q) = self.incoming_queue.lock() {
            std::mem::take(&mut *q)
        } else {
            Vec::new()
        }
    }
}

impl Drop for MessagingHost {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        for (_, info) in self.terminals.drain() {
            if let Some(inst) = &info.mdns_instance {
                let _ = self.discovery.unregister(inst);
            }
        }
        if let Some(handle) = self.listener_thread.take() {
            let _ = handle.join();
        }
    }
}

fn gethostname() -> String {
    #[cfg(windows)]
    {
        std::env::var("COMPUTERNAME").unwrap_or_else(|_| "unknown-host".to_string())
    }
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        let res = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
        if res == 0 {
            let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            if let Ok(name) = std::str::from_utf8(&buf[..len]) {
                let trimmed = name.trim();
                let clean = trimmed.strip_suffix(".local").unwrap_or(trimmed);
                if !clean.is_empty() {
                    return clean.to_string();
                }
            }
        }
        std::env::var("HOSTNAME").unwrap_or_else(|_| "unknown-host".to_string())
    }
    #[cfg(not(any(windows, unix)))]
    {
        std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "unknown-host".to_string())
    }
}


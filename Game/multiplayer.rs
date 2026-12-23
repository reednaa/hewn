//! Bounded request queues connect the simulation to two independent listeners.
//! The private agent socket never accepts network clients. A network player is
//! bound to one QUIC connection and cannot request observation data or pick an ID.
use crate::{
    control::Command,
    error::{Error, Res, fail},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    net::SocketAddr,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::oneshot,
    time::timeout,
};
const DEADLINE: Duration = Duration::from_secs(12);
const MAX: usize = 32 * 1024;
const SERVICE: &str = "_hewn._udp.local.";
fn error(e: impl ToString) -> Error {
    Error::new(e.to_string())
}
fn secret() -> Res<String> {
    let mut key = [0; 32];
    SystemRandom::new().fill(&mut key).map_err(error)?;
    Ok(B64.encode(key))
}
fn identity(key: &str, agent: bool) -> Res<u64> {
    if !(32..=128).contains(&key.len()) {
        fail!("Invalid player key")
    }
    let hash = digest::digest(&digest::SHA256, format!("hewn1/{agent}/{key}").as_bytes());
    Ok(u64::from_le_bytes(hash.as_ref()[..8].try_into().unwrap()))
}
fn private_path() -> Res<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or_else(|| Error::new("Missing home directory"))?);
    let path = home.join(".hewn");
    if !path.exists() {
        fs::DirBuilder::new().mode(0o700).create(&path)?;
    }
    let m = fs::symlink_metadata(&path)?;
    if !m.is_dir() || m.mode() & 0o077 != 0 || m.uid() != fs::metadata(home)?.uid() {
        fail!("Expected a private ~/.hewn directory")
    }
    Ok(path)
}
fn player_secret() -> Res<String> {
    let p = private_path()?.join("player");
    if p.exists() {
        return Ok(fs::read_to_string(p)?);
    }
    let key = secret()?;
    fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(p)?.write_all(key.as_bytes())?;
    Ok(key)
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Packet {
    pub method: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub commands: Vec<Command>,
    #[serde(default)]
    pub tick: Option<u64>,
}
impl Packet {
    pub fn new(method: &str) -> Self {
        Self { method: method.into(), commands: vec![], name: String::new(), tick: None }
    }
}
#[derive(Deserialize)]
struct Query {
    key: String,
    #[serde(flatten)]
    packet: Packet,
}
pub type Reply = (Value, Vec<u8>);
pub struct Request {
    pub id: u64,
    pub connection: u64,
    pub agent: bool,
    pub msg: Packet,
    pub reply: oneshot::Sender<Reply>,
}
pub type Sender = SyncSender<Request>;
pub struct Lobby {
    pub tx: Sender,
    pub rx: Receiver<Request>,
    pub agents: Option<Server>,
    pub net: Option<Server>,
    pub client: Option<Client>,
    pub live: HashMap<u64, (u64, Instant)>,
    pub last_save: u64,
    pub denied: Vec<u64>,
}
impl Default for Lobby {
    fn default() -> Self {
        let (tx, rx) = mpsc::sync_channel(32);
        Self { tx, rx, agents: None, net: None, client: None, live: Default::default(), last_save: 0, denied: vec![] }
    }
}
async fn dispatch(tx: &Sender, id: u64, connection: u64, agent: bool, msg: Packet) -> Reply {
    let (reply, rx) = oneshot::channel();
    if tx.try_send(Request { id, connection, agent, msg, reply }).is_ok() {
        if let Ok(Ok(res)) = timeout(DEADLINE, rx).await {
            return res;
        }
    }
    (json!({"error":"World busy or closed"}), vec![])
}
pub struct Server {
    pub invite: String,
    pub address: SocketAddr,
    path: Option<PathBuf>,
    stop: Option<oneshot::Sender<()>>,
    bonjour: Option<mdns_sd::ServiceDaemon>,
}
impl Drop for Server {
    fn drop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(p) = &self.path {
            let _ = fs::remove_file(p);
        }
        if let Some(md) = &self.bonjour {
            let _ = md.shutdown();
        }
    }
}
fn runtime() -> Res<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread().enable_all().build()?)
}
impl Server {
    pub fn local(tx: Sender) -> Res<Self> {
        Self::local_at(tx, private_path()?)
    }
    pub(crate) fn local_at(tx: Sender, root: PathBuf) -> Res<Self> {
        let path = root.join(format!("agent-{}.sock", std::process::id()));
        if path.exists() && std::os::unix::net::UnixStream::connect(&path).is_err() {
            fs::remove_file(&path)?;
        }
        let rt = runtime()?;
        let socket = {
            let _guard = rt.enter();
            tokio::net::UnixListener::bind(&path)?
        };
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        let (stop, mut end) = oneshot::channel();
        std::thread::spawn(move || {
            rt.block_on(async move {
                let limit = Arc::new(tokio::sync::Semaphore::new(12));
                loop {
                    let Ok((mut stream, _)) = (tokio::select! { _=&mut end=>break, result=socket.accept()=>result }) else { break };
                    let Ok(permit) = limit.clone().try_acquire_owned() else { continue };
                    let tx = tx.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        let _ = timeout(DEADLINE + Duration::from_secs(2), async {
                            let len = stream.read_u32().await? as usize;
                            if len > MAX {
                                return Ok::<_, std::io::Error>(());
                            }
                            let mut buf = vec![0; len];
                            stream.read_exact(&mut buf).await?;
                            let (mut v, image) = match serde_json::from_slice::<Query>(&buf) {
                                Ok(q) => match identity(&q.key, true) {
                                    Ok(id) => dispatch(&tx, id, 0, true, q.packet).await,
                                    Err(e) => (json!({"error":e.0}), vec![]),
                                },
                                Err(e) => (json!({"error":e.to_string()}), vec![]),
                            };
                            v["png_bytes"] = json!(image.len());
                            let json = v.to_string();
                            stream.write_u32(json.len() as u32).await?;
                            stream.write_all(json.as_bytes()).await?;
                            stream.write_all(&image).await
                        })
                        .await;
                    });
                }
            })
        });
        Ok(Self { path: Some(path), stop: Some(stop), invite: String::new(), address: ([127, 0, 0, 1], 0).into(), bonjour: None })
    }
    pub fn host(tx: Sender, addr: SocketAddr) -> Res<Self> {
        let keys = rcgen::generate_simple_self_signed(vec!["hewn.local".into()]).map_err(error)?;
        let cert = keys.cert.der().clone();
        let key = rustls::pki_types::PrivatePkcs8KeyDer::from(keys.signing_key.serialize_der());
        let mut config = quinn::ServerConfig::with_single_cert(vec![cert.clone()], key.into()).map_err(error)?;
        let mut transport = quinn::TransportConfig::default();
        transport.max_concurrent_bidi_streams(1u32.into()).max_concurrent_uni_streams(0u32.into()).datagram_receive_buffer_size(None);
        config.transport_config(Arc::new(transport));
        let rt = runtime()?;
        let server = {
            let _guard = rt.enter();
            quinn::Endpoint::server(config, addr)?
        };
        let address = server.local_addr()?;
        let code = secret()?;
        let md = if address.ip().is_loopback() { None } else { advertise(address.port()).ok() };
        let ip =
            if address.ip().is_unspecified() { lan_address().unwrap_or_else(|| "127.0.0.1".to_owned()) } else { address.ip().to_string() };
        let invite = format!("{ip}:{}/h1/{}/{}", address.port(), B64.encode(cert), code);
        let (stop, mut end) = oneshot::channel();
        std::thread::spawn(move || {
            rt.block_on(async move {
                let limit = Arc::new(tokio::sync::Semaphore::new(16));
                let mut generation = 0;
                loop {
                    let Some(incoming) = (tokio::select! {_=&mut end=>break,result=server.accept()=>result}) else { break };
                    let Ok(permit) = limit.clone().try_acquire_owned() else {
                        incoming.refuse();
                        continue;
                    };
                    let (tx, code) = (tx.clone(), code.clone());
                    generation += 1;
                    tokio::spawn(async move {
                        let _permit = permit;
                        let Ok(Ok(conn)) = timeout(DEADLINE, incoming).await else { return };
                        let Ok(Ok((mut output, mut input))) = timeout(DEADLINE, conn.accept_bi()).await else { return };
                        let Ok(Ok(hello)) = timeout(DEADLINE, receive(&mut input, MAX)).await else { return };
                        let Ok((token, key, name)) = serde_json::from_slice::<(String, String, String)>(&hello) else { return };
                        if token != code {
                            return;
                        }
                        let Ok(id) = identity(&key, false) else { return };
                        let mut msg = Packet::new("join");
                        msg.name = name;
                        loop {
                            let (v, bytes) = dispatch(&tx, id, generation, false, msg).await;
                            let sent = timeout(DEADLINE, async {
                                send(&mut output, v.to_string().as_bytes()).await?;
                                send(&mut output, &bytes).await
                            })
                            .await;
                            if !matches!(sent, Ok(Ok(()))) || v.get("error").is_some() {
                                break;
                            }
                            let Ok(Ok(data)) = timeout(DEADLINE, receive(&mut input, MAX)).await else { break };
                            let Ok(next) = serde_json::from_slice::<Packet>(&data) else { break };
                            if next.method != "frame" {
                                break;
                            }
                            msg = next;
                        }
                        let _ = output.finish();
                        let _ = dispatch(&tx, id, generation, false, Packet::new("leave")).await;
                        let _ = timeout(Duration::from_secs(1), output.stopped()).await;
                    });
                }
                server.close(0u32.into(), b"Session ended");
            })
        });
        Ok(Self { invite, address, path: None, stop: Some(stop), bonjour: md })
    }
}
fn lan_address() -> Option<String> {
    // Use the interface selected for the link-local multicast route. No packet is sent.
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("224.0.0.251:5353").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}
fn advertise(port: u16) -> Res<mdns_sd::ServiceDaemon> {
    let daemon = mdns_sd::ServiceDaemon::new().map_err(error)?;
    let info = mdns_sd::ServiceInfo::new(SERVICE, &format!("Hewn {port}"), &format!("hewn-{port}.local."), "", port, None)
        .map_err(error)?
        .enable_addr_auto();
    daemon.register(info).map_err(error)?;
    Ok(daemon)
}
pub fn browse() -> Res<Vec<String>> {
    let daemon = mdns_sd::ServiceDaemon::new().map_err(error)?;
    let results = daemon.browse(SERVICE).map_err(error)?;
    let mut found = vec![];
    let start = Instant::now();
    while start.elapsed().as_secs_f32() < 1.2 {
        if let Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) = results.recv_timeout(Duration::from_millis(100)) {
            for ip in info.get_addresses_v4() {
                found.push(format!("{ip}:{}", info.get_port()));
            }
        }
    }
    let _ = daemon.shutdown();
    found.sort();
    found.dedup();
    Ok(found)
}
async fn send(s: &mut quinn::SendStream, data: &[u8]) -> Res {
    s.write_all(&(data.len() as u32).to_be_bytes()).await.map_err(error)?;
    s.write_all(data).await.map_err(error)
}
async fn receive(s: &mut quinn::RecvStream, max: usize) -> Res<Vec<u8>> {
    let mut bytes = [0; 4];
    s.read_exact(&mut bytes).await.map_err(error)?;
    let n = u32::from_be_bytes(bytes) as usize;
    if n > max {
        fail!("Oversized message")
    }
    let mut buf = vec![0; n];
    s.read_exact(&mut buf).await.map_err(error)?;
    Ok(buf)
}
pub struct Client {
    pub inputs: SyncSender<Command>,
    pub frames: Receiver<Res<Reply>>,
}
impl Client {
    pub fn connect(invite: &str, name: &str) -> Res<Self> {
        Self::with_key(invite, name, player_secret()?)
    }
    pub fn with_key(invite: &str, name: &str, key: String) -> Res<Self> {
        let parts = invite.trim().split('/').collect::<Vec<_>>();
        if parts.len() != 4 || parts[1] != "h1" || invite.len() > 4096 {
            fail!("Paste a Hewn invite")
        }
        let addr = parts[0].parse::<SocketAddr>().map_err(error)?;
        let mut roots = rustls::RootCertStore::empty();
        roots.add(B64.decode(parts[2]).map_err(error)?.into()).map_err(error)?;
        let config = quinn::ClientConfig::with_root_certificates(Arc::new(roots)).map_err(error)?;
        let hello = serde_json::to_vec(&(parts[3], key, name)).map_err(error)?;
        let rt = runtime()?;
        let (inputs, rx) = mpsc::sync_channel(256);
        let (tx, frames) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            let result: Res = rt.block_on(async {
                let mut client = quinn::Endpoint::client(([0, 0, 0, 0], 0).into())?;
                client.set_default_client_config(config);
                let conn = timeout(DEADLINE, client.connect(addr, "hewn.local").map_err(error)?).await.map_err(error)?.map_err(error)?;
                let (mut output, mut input) = conn.open_bi().await.map_err(error)?;
                send(&mut output, &hello).await?;
                loop {
                    let raw = timeout(DEADLINE, receive(&mut input, 256 * 1024)).await.map_err(error)??;
                    let bytes = timeout(DEADLINE, receive(&mut input, 16 * 1024 * 1024)).await.map_err(error)??;
                    let state: Value = serde_json::from_slice(&raw).map_err(error)?;
                    if let Some(e) = state["error"].as_str() {
                        fail!("{e}")
                    }
                    if tx.send(Ok((state, bytes))).is_err() {
                        break;
                    }
                    let mut next = Packet::new("frame");
                    next.commands = rx.try_iter().take(48).collect();
                    send(&mut output, &serde_json::to_vec(&next).map_err(error)?).await?;
                }
                conn.close(0u32.into(), b"Left");
                Ok(())
            });
            if let Err(e) = result {
                let _ = tx.send(Err(e));
            }
        });
        Ok(Self { inputs, frames })
    }
}

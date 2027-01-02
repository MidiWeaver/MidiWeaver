//! `midiweaver web`: a page that shows a configuration and what the engine does
//! with it, for the browsers of the local network. It is another process than
//! the engine: if it fails, the music goes on. It can also change the files.

mod access;
mod draft;
mod found;
mod http;
mod load;
mod trial;
mod watch;

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind, IsTerminal};
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::handshake::derive_accept_key;
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Error, Message, WebSocket};

use self::access::Access;
use self::http::{Failure, Request, Steady, respond};
use self::trial::Tries;
use self::watch::{Page, Watch};
use crate::control::{self, Engine};

const PORT: u16 = 8080;
/// Where the package puts the page.
const PAGE: &str = "/usr/share/midiweaver/web";
/// More browsers than this are turned away.
const CLIENTS: usize = 32;
/// How long a browser may keep us waiting.
const PATIENCE: Duration = Duration::from_secs(5);
/// After a wrong code, for everybody: nobody can try many.
const PAUSE: Duration = Duration::from_secs(1);
/// How often a page that is open must show that it is still there.
const PING: Duration = Duration::from_secs(15);
/// The longest body of a request, in bytes: a code, or a draft from someone who
/// has given it.
const CODE: usize = 256;
const DRAFT: usize = 1024 * 1024;
const COOKIE: &str = "midiweaver";
const ON_STAGE: &str = "nothing can be changed on stage";

#[derive(Debug, PartialEq, Eq)]
pub struct Options {
    pub port: u16,
    pub page: PathBuf,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            port: PORT,
            page: PAGE.into(),
        }
    }
}

pub fn web(dir: &Path, options: &Options) -> Result<(), String> {
    let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.into());
    crate::recover(&dir);
    let page = read_page(&options.page)?;
    let access = access::file()?;
    let code = Access::open(&access)?.code();
    let listener = listen(options.port)
        .map_err(|error| format!("cannot use the port {}: {error}", options.port))?;
    let port = listener.local_addr().map_err(|error| error.to_string())?;
    println!("open {}", address(port.port()));
    // A log is not a place for it.
    if io::stdout().is_terminal() {
        println!("code: {code}");
    }
    let server = Arc::new(Server {
        page,
        access,
        watch: Watch::start(&dir, control::folders),
        dir,
        attempts: Mutex::new(()),
    });
    let clients = Arc::new(AtomicUsize::new(0));
    for client in listener.incoming() {
        let Ok(client) = client else {
            // Too many open files, for example: it may get better.
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        if clients.fetch_add(1, Ordering::Relaxed) >= CLIENTS {
            clients.fetch_sub(1, Ordering::Relaxed);
            continue;
        }
        let (server, clients) = (Arc::clone(&server), Arc::clone(&clients));
        thread::spawn(move || {
            // A browser that is gone is no problem.
            let _ = server.serve(client);
            clients.fetch_sub(1, Ordering::Relaxed);
        });
    }
    Ok(())
}

/// `midiweaver web-code`.
pub fn code(renew: bool) -> Result<(), String> {
    let file = access::file()?;
    let access = if renew {
        Access::renew(&file)
    } else {
        Access::open(&file)
    };
    println!("{}", access?.code());
    Ok(())
}

/// On every address of this computer.
fn listen(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv6Addr::UNSPECIFIED, port))
        .or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)))
}

/// The name that a Pi announces on the local network.
fn address(port: u16) -> String {
    let name = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    format!("http://{}.local:{port}", name.trim())
}

/// By path, with their types.
type Files = BTreeMap<String, (&'static str, Vec<u8>)>;

/// The files of the page. There are few of them, and nothing else can be asked
/// for.
fn read_page(folder: &Path) -> Result<Files, String> {
    let mut files = Files::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        let failed = |error: io::Error| {
            format!(
                "{}: {error}\nthe page comes with the package, or from `npm run build` in `web`",
                next.display()
            )
        };
        for entry in fs::read_dir(&next).map_err(failed)? {
            let path = entry.map_err(failed)?.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let extension = path.extension().and_then(|end| end.to_str());
            let kind = match extension {
                Some("html") => "text/html; charset=utf-8",
                Some("js") => "text/javascript; charset=utf-8",
                Some("css") => "text/css; charset=utf-8",
                Some("svg") => "image/svg+xml",
                Some("woff2") => "font/woff2",
                _ => "text/plain; charset=utf-8",
            };
            let name = path.strip_prefix(folder).unwrap_or(&path);
            let name = format!("/{}", name.to_string_lossy());
            files.insert(name, (kind, fs::read(&path).map_err(failed)?));
        }
    }
    if files.contains_key(INDEX) {
        Ok(files)
    } else {
        Err(format!("{}: there is no page here", folder.display()))
    }
}

const INDEX: &str = "/index.html";

struct Server {
    page: Files,
    /// The file of the code. Read each time, since a command can change it.
    access: PathBuf,
    watch: Watch,
    dir: PathBuf,
    /// Held while a wrong code is answered.
    attempts: Mutex<()>,
}

impl Server {
    fn serve(&self, stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        stream.set_nodelay(true)?;
        let mut stream = Steady(stream);
        let request = match Request::read(&mut stream, |request| {
            let has_draft = matches!(&*request.path, "/api/check" | "/api/apply");
            if has_draft && self.is_known(request) {
                DRAFT
            } else {
                CODE
            }
        }) {
            Ok(request) => request,
            Err(Failure::Gone) => return Ok(()),
            Err(Failure::Wrong(status)) => return respond(&mut stream, status, "", b""),
        };
        match (&*request.method, &*request.path) {
            ("GET", "/api/session") => {
                let status = if self.is_known(&request) { 204 } else { 401 };
                respond(&mut stream, status, "Cache-Control: no-store\r\n", b"")
            }
            ("POST", "/api/session") => self.open(&request, &mut stream),
            ("GET", "/api/live") => self.follow(&request, stream),
            ("POST", "/api/texts") => {
                self.answer(&request, &mut stream, |_| draft::texts(&self.dir))
            }
            ("POST", "/api/check") => self.answer(&request, &mut stream, |content| {
                draft::check(&self.dir, content)
            }),
            ("POST", "/api/apply") => self.answer(&request, &mut stream, |content| {
                let reload = || Ok(control::reload_folder(&self.dir)?.is_some());
                self.leave_alone()?;
                draft::apply(&self.dir, content, reload)
            }),
            ("GET", path) => self.send_file(path, &mut stream),
            _ => respond(&mut stream, 405, "", b""),
        }
    }

    /// Fails on stage. The engine is asked, since nobody follows the switch while
    /// no page is open.
    fn leave_alone(&self) -> Result<(), String> {
        let engine = Engine::find(&control::folders(), &self.dir);
        let live = engine.ok().flatten().and_then(|mut engine| {
            let live = engine.ask(&json!({ "call": "live" }));
            live.ok()
        });
        let by_switch = live.is_some_and(|live| live["stage"].is_string());
        if by_switch || self.watch.is_on_stage() {
            return Err(ON_STAGE.into());
        }
        Ok(())
    }

    fn send_file(&self, path: &str, stream: &mut Steady) -> io::Result<()> {
        let path = if path == "/" { INDEX } else { path };
        let Some((kind, content)) = self.page.get(path) else {
            return respond(stream, 404, "", b"");
        };
        // The names of the others change with their content.
        let keep = if path.starts_with("/assets/") {
            "max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        let headers = format!("Content-Type: {kind}\r\nCache-Control: {keep}\r\n");
        respond(stream, 200, &headers, content)
    }

    fn is_known(&self, request: &Request) -> bool {
        let Some(key) = request.cookie(COOKIE) else {
            return false;
        };
        Access::open(&self.access).is_ok_and(|access| access.is_key(key))
    }

    /// A browser gives the code, and receives the key.
    fn open(&self, request: &Request, stream: &mut Steady) -> io::Result<()> {
        if !request.is_from_here() {
            return respond(stream, 403, "", b"");
        }
        let Ok(access) = Access::open(&self.access) else {
            return respond(stream, 503, "", b"");
        };
        let is_right = {
            let _others = self.attempts.lock().unwrap_or_else(PoisonError::into_inner);
            let is_right = access.is_code(&String::from_utf8_lossy(&request.body));
            if !is_right {
                thread::sleep(PAUSE);
            }
            is_right
        };
        if !is_right {
            return respond(stream, 401, "Cache-Control: no-store\r\n", b"");
        }
        // As long as a browser accepts to keep it.
        let cookie = format!(
            "Set-Cookie: {COOKIE}={}; Path=/; Max-Age=34560000; HttpOnly; SameSite=Strict\r\n\
             Cache-Control: no-store\r\n",
            access.key()
        );
        respond(stream, 204, &cookie, b"")
    }

    /// Answers a request in JSON of someone who has given the code.
    fn answer(
        &self,
        request: &Request,
        stream: &mut Steady,
        answer: impl FnOnce(&[u8]) -> Result<String, String>,
    ) -> io::Result<()> {
        if !request.is_from_here() {
            return respond(stream, 403, "", b"");
        }
        if !self.is_known(request) {
            return respond(stream, 401, "", b"");
        }
        let (status, answer) = match answer(&request.body) {
            Ok(answer) => (200, answer),
            Err(problem) => (400, json!({ "failed": problem }).to_string()),
        };
        let headers = "Content-Type: application/json\r\nCache-Control: no-store\r\n";
        respond(stream, status, headers, answer.as_bytes())
    }

    /// Keeps a page up to date until it is closed.
    fn follow(&self, request: &Request, mut stream: Steady) -> io::Result<()> {
        if !request.is_from_here() {
            return respond(&mut stream, 403, "", b"");
        }
        if !self.is_known(request) {
            return respond(&mut stream, 401, "", b"");
        }
        let upgrade = request.header("upgrade").unwrap_or_default();
        let version = request.header("sec-websocket-version");
        let key = request.header("sec-websocket-key");
        let (Some(key), true, Some("13")) =
            (key, upgrade.eq_ignore_ascii_case("websocket"), version)
        else {
            return respond(&mut stream, 400, "", b"");
        };
        let headers = format!(
            "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n",
            derive_accept_key(key.as_bytes())
        );
        respond(&mut stream, 101, &headers, b"")?;
        // This is also how often the page receives something new.
        stream.0.set_read_timeout(Some(watch::TICK))?;
        let limits = WebSocketConfig::default()
            .read_buffer_size(4096)
            .write_buffer_size(0)
            .max_message_size(Some(64 * 1024))
            .max_frame_size(Some(64 * 1024));
        let mut socket = WebSocket::from_raw_socket(stream, Role::Server, Some(limits));
        // Until then, the page is counted among those that are open.
        let mut page = self.watch.page();
        match self.talk(request, &mut page, &mut socket) {
            Ok(()) | Err(Error::ConnectionClosed | Error::AlreadyClosed) => Ok(()),
            Err(Error::Io(error)) => Err(error),
            Err(error) => Err(io::Error::other(error)),
        }
    }

    fn talk(
        &self,
        request: &Request,
        page: &mut Page,
        socket: &mut WebSocket<Steady>,
    ) -> Result<(), Error> {
        let mut heard = Instant::now();
        let mut pinged = Instant::now();
        let mut tries = Tries::new();
        let mut rest = watch::TICK;
        loop {
            // The page hears each note of its trial when it is played.
            let next = tries.rest(watch::TICK);
            if next != rest {
                rest = next;
                socket.get_ref().0.set_read_timeout(Some(rest))?;
            }
            if self.watch.is_on_stage() {
                tries = Tries::new();
            }
            match socket.read() {
                Ok(Message::Text(text)) => {
                    heard = Instant::now();
                    if let Err(problem) = self.call(&text, page, &mut tries) {
                        let answer = json!({ "failed": problem }).to_string();
                        socket.send(Message::text(answer))?;
                    }
                }
                Ok(_) => heard = Instant::now(),
                Err(Error::Io(error))
                    if [ErrorKind::WouldBlock, ErrorKind::TimedOut].contains(&error.kind()) => {}
                Err(error) => return Err(error),
            }
            for news in page.news() {
                socket.send(Message::Text(news))?;
            }
            if let Some(sound) = tries.sound() {
                socket.send(Message::text(sound))?;
            }
            if let Some(news) = tries.news() {
                socket.send(Message::text(news))?;
            }
            if pinged.elapsed() > PING {
                pinged = Instant::now();
                // It is gone without a word, or the code has changed.
                if heard.elapsed() > PING * 3 || !self.is_known(request) {
                    socket.close(None)?;
                    return Ok(());
                }
                socket.send(Message::Ping(Vec::new().into()))?;
            }
        }
    }

    /// What a page asks: to hear what comes from the devices, to see what goes
    /// through the engine, to find the devices of its draft, to go on stage or
    /// leave it, to try a patch, or something of the engine.
    fn call(&self, text: &str, page: &mut Page, tries: &mut Tries) -> Result<(), String> {
        let request: Value = serde_json::from_str(text).map_err(|_| "this is not JSON")?;
        if request["call"] == "listen" {
            page.listen(request["controls"] == true, request["pins"] == true);
            return Ok(());
        }
        if request["call"] == "log" {
            page.log(request["on"] == true);
            return Ok(());
        }
        if request["call"] == "devices" {
            page.look_for(&request);
            return Ok(());
        }
        if request["call"] == "stage" {
            self.watch.set_stage(request["on"] == true);
            return Ok(());
        }
        // A page that stops its trial is right to.
        if request["call"] == "try" && !request["patch"].is_null() && self.watch.is_on_stage() {
            return Err(ON_STAGE.into());
        }
        if tries.call(&request) {
            return Ok(());
        }
        let request = match request["call"].as_str() {
            Some("scene") => json!({ "call": "scene", "name": request["name"] }),
            Some("panic") => json!({ "call": "panic" }),
            _ => return Err("unknown call".into()),
        };
        let engine = Engine::find(&control::folders(), &self.dir)?;
        let mut engine = engine.ok_or("MidiWeaver is not running")?;
        engine.ask(&request).map(drop)
    }
}

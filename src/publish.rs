//! One Unix stream owns a set of panels. IDs have no meaning across sessions.
use crate::{
    cli::record,
    config::View,
    live::{self, Live, Spec},
    theme::Theme,
};
use gpui::{AsyncApp, WindowHandle, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, BufReader, Write},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt},
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    sync::{Arc, mpsc},
    thread,
};

#[derive(Deserialize)]
struct Request {
    v: u8,
    id: String,
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Action {
    Create {
        view: View,
        title: String,
        unit: Option<String>,
        max: Option<f64>,
        samples: Option<usize>,
        choices: Option<Vec<String>>,
    },
    Append {
        value: Value,
    },
    Update {
        value: Value,
    },
    Inspect {},
    Close {},
}

fn decode(line: &str) -> Result<Request, String> {
    let req: Request = serde_json::from_str(line).map_err(|e| e.to_string())?;
    if req.v != 1 {
        return Err("expected protocol v1".into());
    }
    if req.id.is_empty()
        || req.id.len() > 64
        || !req
            .id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err("invalid panel ID".into());
    }
    Ok(req)
}

fn directory() -> io::Result<PathBuf> {
    let home = PathBuf::from(
        std::env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is required"))?,
    );
    let path = home.join(".telltale");
    match fs::DirBuilder::new().mode(0o700).create(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let meta = path.symlink_metadata()?;
    if !meta.is_dir() || meta.mode() & 0o077 != 0 || meta.uid() != home.metadata()?.uid() {
        return Err(io::Error::other(
            "expected a private ~/.telltale directory (0700)",
        ));
    }
    Ok(path)
}

fn listener() -> io::Result<(File, UnixListener)> {
    let dir = directory()?;
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("server.lock"))?;
    lock.try_lock()
        .map_err(|_| io::Error::other("publisher already running"))?;
    let path = dir.join("v1.sock");
    if let Ok(meta) = path.symlink_metadata() {
        if !meta.file_type().is_socket() {
            return Err(io::Error::other("socket path occupied"));
        }
        fs::remove_file(&path)?;
    }
    Ok((lock, UnixListener::bind(path)?))
}

pub fn client() -> Result<(), String> {
    let stream = UnixStream::connect(directory().map_err(|e| e.to_string())?.join("v1.sock"))
        .map_err(|e| format!("start telltale serve first ({e})"))?;
    let mut socket = BufReader::new(stream);
    let mut input = io::stdin().lock();
    while let Some(line) = record(&mut input).map_err(|e| e.to_string())? {
        writeln!(socket.get_mut(), "{}", line?).map_err(|e| e.to_string())?;
        let reply = record(&mut socket)
            .map_err(|e| e.to_string())?
            .ok_or("server closed")??;
        println!("{reply}");
    }
    Ok(())
}

enum Message {
    Call(u64, Request, mpsc::SyncSender<Value>),
    Disconnect(u64),
}
type Sender = smol::channel::Sender<Message>;

fn connection(
    mut input: impl io::BufRead,
    mut out: impl Write,
    id: u64,
    tx: &Sender,
) -> io::Result<()> {
    while let Some(line) = record(&mut input)? {
        let reply = match line.and_then(|s| decode(&s)) {
            Ok(req) => {
                let (reply, wait) = mpsc::sync_channel(1);
                if tx.send_blocking(Message::Call(id, req, reply)).is_err() {
                    break;
                }
                let Ok(value) = wait.recv() else { break };
                value
            }
            Err(e) => json!({"ok":false,"error":e}),
        };
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Ok(())
}

fn accept(listener: UnixListener, tx: Sender) {
    let count = Arc::new(());
    for (i, stream) in listener.incoming().enumerate() {
        let Ok(stream) = stream else { break };
        if Arc::strong_count(&count) > 32 {
            continue;
        }
        let guard = count.clone();
        let tx = tx.clone();
        thread::spawn(move || {
            let _guard = guard;
            let _ = connection(BufReader::new(&stream), &stream, i as u64, &tx);
            let _ = tx.send_blocking(Message::Disconnect(i as u64));
        });
    }
}

type Panels = HashMap<(u64, String), WindowHandle<Live>>;

async fn handle(
    panels: &mut Panels,
    session: u64,
    req: Request,
    cx: &mut AsyncApp,
) -> Result<Value, String> {
    let key = (session, req.id);
    if let Action::Create {
        view,
        title,
        unit,
        max,
        samples,
        choices,
    } = req.action
    {
        if panels.contains_key(&key) {
            return Err("panel already exists".into());
        }
        if panels.len() >= 32 {
            return Err("panel limit reached".into());
        }
        let mut spec = Spec::new(view);
        spec.title = title;
        spec.unit = unit.unwrap_or_default();
        spec.max = max;
        if let Some(samples) = samples {
            spec.samples = samples
        }
        spec.validate()?;
        let choices = choices.unwrap_or_default();
        if choices.len() > 6 || choices.iter().any(|s| s.trim().is_empty() || s.len() > 48) {
            return Err("provide at most six short choices".into());
        }
        let options = cx.update(|cx| live::options(&spec, panels.len(), cx));
        let window = cx
            .open_window(options, move |_, cx| {
                cx.new(|cx| {
                    let mut panel = Live::new(spec, cx);
                    panel.publisher(session, choices);
                    panel
                })
            })
            .await
            .map_err(|e| e.to_string())?;
        panels.insert(key, window);
        return Ok(json!({"ok":true}));
    }
    let handle = *panels.get(&key).ok_or("unknown panel in this session")?;
    if matches!(req.action, Action::Close {}) {
        panels.remove(&key);
    }
    handle
        .update(cx, |panel, window, cx| {
            let append = matches!(req.action, Action::Append { .. });
            match req.action {
                Action::Update { value } | Action::Append { value } => {
                    let text = match value {
                        Value::String(s) => s,
                        Value::Number(n) => n.to_string(),
                        _ => return Err("expected text or a number".into()),
                    };
                    panel.ingest(text, append, cx)?;
                }
                Action::Inspect {} => return Ok(panel.summary()),
                Action::Close {} => window.remove_window(),
                Action::Create { .. } => unreachable!(),
            }
            Ok(json!({"ok":true}))
        })
        .map_err(|_| "panel closed".to_string())?
}

pub fn serve() -> Result<(), String> {
    let (_lock, listener) = listener().map_err(|e| e.to_string())?;
    let (tx, rx) = smol::channel::bounded(32);
    thread::spawn(move || accept(listener, tx));
    service(rx);
    Ok(())
}

pub fn stdio() {
    let (tx, rx) = smol::channel::bounded(1);
    thread::spawn(move || {
        let _ = connection(io::stdin().lock(), io::stdout().lock(), 0, &tx);
    });
    service(rx);
}

fn service(rx: smol::channel::Receiver<Message>) {
    gpui_platform::application().run(move |cx| {
        cx.set_global(Theme::new(&Default::default(), true));
        cx.spawn(async move |cx| {
            let mut panels = Panels::new();
            while let Ok(msg) = rx.recv().await {
                cx.update(|cx| panels.retain(|_, w| w.read(cx).is_ok()));
                match msg {
                    Message::Call(owner, req, reply) => {
                        let result = handle(&mut panels, owner, req, cx)
                            .await
                            .unwrap_or_else(|e| json!({"ok":false,"error":e}));
                        let _ = reply.send(result);
                    }
                    Message::Disconnect(owner) => {
                        for ((session, _), window) in &panels {
                            if *session == owner {
                                let _ = window.update(cx, |p, _, cx| p.disconnect(cx));
                            }
                        }
                    }
                }
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "snapshot")]
    #[gpui::test]
    async fn ids_are_private_per_connection(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::new(&Default::default(), true)));
        let mut app = cx.to_async();
        let mut panels = Panels::new();
        let create = r#"{"v":1,"op":"create","view":"chart","id":"same","title":"Job"}"#;
        let close = r#"{"v":1,"op":"close","id":"same"}"#;
        handle(&mut panels, 1, decode(create).unwrap(), &mut app)
            .await
            .unwrap();
        assert!(
            handle(&mut panels, 2, decode(close).unwrap(), &mut app)
                .await
                .is_err()
        );
        handle(&mut panels, 2, decode(create).unwrap(), &mut app)
            .await
            .unwrap();
        assert_eq!(panels.len(), 2);
        handle(&mut panels, 1, decode(close).unwrap(), &mut app)
            .await
            .unwrap();
        assert_eq!(panels.len(), 1);
    }

    #[test]
    fn whitelist_only_native_operations() {
        assert!(decode(r#"{"v":1,"op":"create","view":"chart","id":"a","title":"Rate"}"#).is_ok());
        for bad in [
            r#"{"v":1,"op":"create","view":"chart","id":"a","title":"a","command":"date"}"#,
            r#"{"v":1,"op":"close","id":"x","command":"date"}"#,
            r#"{"v":2,"op":"inspect","id":"x"}"#,
            r#"{"v":1,"op":"exec","id":"x"}"#,
        ] {
            assert!(decode(bad).is_err(), "{bad}")
        }
    }
}

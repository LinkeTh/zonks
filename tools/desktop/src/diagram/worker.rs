//! The native transport for the editor's render-worker protocol. One session
//! per child. The parent can kill a blocked render without blocking the UI.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use zonks_wasm::api::{self, Renderer};

const FRAME_LIMIT: usize = 64 << 20;
const SVG_LIMIT: usize = 32 << 20;
/// The work budget bounds a render, as in the browser build. This
/// wall-clock stop only ends a worker that hangs: it counts from when the
/// worker starts the request and lies well beyond what the budgets the editor
/// sets allow (the largest sample with the limits lifted takes about 4 s in
/// WebAssembly).
const SAFETY_STOP: Duration = Duration::from_secs(60);

#[derive(Default, Clone)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

fn write_frame(mut out: impl Write, msg: &[u8]) -> io::Result<()> {
    if msg.len() > FRAME_LIMIT {
        return Err(io::Error::other("Renderer frame too large"));
    }
    out.write_all(&(msg.len() as u32).to_be_bytes())?;
    out.write_all(msg)?;
    out.flush()
}
fn read_frame(mut input: impl Read) -> io::Result<Vec<u8>> {
    let mut size = [0; 4];
    input.read_exact(&mut size)?;
    let size = u32::from_be_bytes(size) as usize;
    if size > FRAME_LIMIT {
        return Err(io::Error::other("Renderer frame too large"));
    }
    let mut data = vec![0; size];
    input.read_exact(&mut data)?;
    Ok(data)
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Request {
    Init {
        fallback_fonts: bool,
    },
    Render {
        req_id: u64,
        source: String,
        /// Read as the WebAssembly binding reads them
        /// (`api::parse_options`): invalid options fail the render.
        options: Value,
    },
    IconPack {
        req_id: u64,
        name: String,
        iconify: String,
    },
    RemoveIconPack {
        req_id: u64,
        name: String,
    },
}

fn answer(renderer: &mut Renderer, request: Request) -> Value {
    match request {
        Request::Init { fallback_fonts } => {
            let mut fonts = zonks::fonts::default();
            if !fallback_fonts {
                let count = fonts.bytes().len() - zonks::fonts::FALLBACK_FILES.len();
                fonts = zonks::fonts::FontSet::new(
                    fonts.bytes().take(count).map(<[u8]>::to_vec).collect(),
                );
            }
            renderer.set_fonts(fonts);
            json!({"type":"ready","version":api::version(),"themes":api::themes(),"looks":api::looks(),"native":true,"fonts":{"source":"bundled"}})
        }
        Request::Render {
            req_id,
            source,
            options,
        } => {
            let start = Instant::now();
            let detected = if source.len() <= zonks::engine::MAX_SOURCE_BYTES {
                api::detect(&source)
            } else {
                Value::Null
            };
            let result = api::parse_options(&options.to_string())
                .and_then(|options| {
                    renderer.render(&source, options, || {
                        SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis() as i64
                    })
                })
                .and_then(|svg| {
                    if svg.len() <= SVG_LIMIT {
                        Ok(svg)
                    } else {
                        Err(api::configuration_error(
                            "Renderer SVG exceeds 32 MiB".into(),
                        ))
                    }
                });
            let ms = start.elapsed().as_secs_f64() * 1000.;
            match result {
                Ok(svg) => {
                    json!({"type":"rendered","reqId":req_id,"svg":svg,"detected":detected,"ms":ms,"warnings":renderer.last_render_warnings()})
                }
                Err(error) => {
                    json!({"type":"failed","reqId":req_id,"error":error,"detected":detected,"ms":ms})
                }
            }
        }
        Request::IconPack {
            req_id,
            name,
            iconify,
        } => match renderer.register_iconify_pack(&name, &iconify) {
            Ok(icons) => json!({"type":"iconPackAdded","reqId":req_id,"name":name,"icons":icons}),
            Err(error) => json!({"type":"iconPackFailed","reqId":req_id,"name":name,"error":error}),
        },
        Request::RemoveIconPack { req_id, name } => {
            renderer.remove_icon_pack(&name);
            json!({"type":"iconPackRemoved","reqId":req_id,"name":name})
        }
    }
}

/// Answers one frame. A request the worker cannot decode fails as a
/// configuration error of that request (as the WebAssembly worker answers
/// invalid input), and the worker keeps serving.
fn reply(renderer: &mut Renderer, bytes: &[u8]) -> Value {
    match serde_json::from_slice::<Request>(bytes) {
        Ok(request) => answer(renderer, request),
        Err(error) => undecodable(bytes, &error),
    }
}

fn undecodable(bytes: &[u8], error: &serde_json::Error) -> Value {
    let message = serde_json::from_slice::<Value>(bytes).unwrap_or(Value::Null);
    let error = api::configuration_error(format!("renderer request: {error}"));
    let req_id = &message["reqId"];
    match message["type"].as_str() {
        Some("init") => json!({"type":"initError","message":error["display"]}),
        Some("iconPack" | "removeIconPack") => {
            json!({"type":"iconPackFailed","reqId":req_id,"name":message["name"],"error":error})
        }
        _ => json!({"type":"failed","reqId":req_id,"error":error,"detected":null,"ms":0}),
    }
}

/// Serves frames until the parent closes the input.
fn serve(renderer: &mut Renderer, mut input: impl Read, mut out: impl Write) -> io::Result<()> {
    loop {
        let bytes = match read_frame(&mut input) {
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            result => result?,
        };
        let reply = reply(renderer, &bytes);
        write_frame(&mut out, &serde_json::to_vec(&reply)?)?;
    }
}

pub fn run() -> io::Result<()> {
    let mut renderer = Renderer::new(zonks::fonts::default());
    serve(&mut renderer, io::stdin().lock(), io::stdout().lock())
}

/// A job's progress on the worker's pipes: started (the worker reads it
/// now; the jobs before it are done), then done.
enum Progress {
    Started,
    Done(io::Result<Vec<u8>>),
}

type Job = (Vec<u8>, mpsc::Sender<Progress>);

#[derive(Debug, PartialEq)]
enum Wait {
    TimedOut,
    Stopped,
}

/// Sends the jobs to the worker one at a time; the connection ends at the
/// first broken frame.
fn connect(
    mut input: impl Write + Send + 'static,
    mut output: impl Read + Send + 'static,
) -> mpsc::Sender<Job> {
    let (jobs, requests) = mpsc::channel::<Job>();
    std::thread::spawn(move || {
        for (bytes, progress) in requests {
            let _ = progress.send(Progress::Started);
            let result = write_frame(&mut input, &bytes).and_then(|()| read_frame(&mut output));
            let failed = result.is_err();
            let _ = progress.send(Progress::Done(result));
            if failed {
                break;
            }
        }
    });
    jobs
}

/// Waits for a job's reply. The time it waits behind earlier jobs does not
/// count: `limit` starts when the worker starts the job.
fn wait(progress: &mpsc::Receiver<Progress>, limit: Duration) -> Result<io::Result<Vec<u8>>, Wait> {
    let mut deadline: Option<Instant> = None;
    loop {
        let event = match deadline {
            None => progress.recv().map_err(|_| Wait::Stopped)?,
            Some(deadline) => progress
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|error| match error {
                    mpsc::RecvTimeoutError::Timeout => Wait::TimedOut,
                    mpsc::RecvTimeoutError::Disconnected => Wait::Stopped,
                })?,
        };
        match event {
            Progress::Started => deadline = Some(Instant::now() + limit),
            Progress::Done(result) => return Ok(result),
        }
    }
}

struct Process {
    id: String,
    child: Child,
    jobs: mpsc::Sender<Job>,
}
impl Process {
    fn start(id: String) -> io::Result<Self> {
        let mut command = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .arg("--renderer-worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().expect("piped stdin");
        let output = child.stdout.take().expect("piped stdout");
        let jobs = connect(input, output);
        Ok(Self { id, child, jobs })
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
pub struct Supervisor(Mutex<Option<Process>>);
impl Supervisor {
    pub fn stop(&self, id: &str) {
        // The slot holds no invariant a panic elsewhere could break.
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.as_ref().is_some_and(|p| p.id == id) {
            slot.take();
        }
    }
    pub fn exchange(&self, id: String, message: Value) -> Result<Value, String> {
        let bytes = serde_json::to_vec(&message).map_err(|e| e.to_string())?;
        if bytes.len() > FRAME_LIMIT {
            return Err("Renderer request too large".into());
        }
        let (send, progress) = mpsc::channel();
        {
            let mut slot = self.0.lock().map_err(|e| e.to_string())?;
            if message["type"] == "init" {
                *slot = Some(Process::start(id.clone()).map_err(|e| e.to_string())?);
            }
            let process = slot
                .as_ref()
                .filter(|p| p.id == id)
                .ok_or("Renderer replaced")?;
            process
                .jobs
                .send((bytes, send))
                .map_err(|_| "Renderer stopped")?;
        }
        let result = match wait(&progress, SAFETY_STOP) {
            Err(Wait::TimedOut) => {
                self.stop(&id);
                if message["type"] == "render" {
                    return Ok(json!({"type":"timedOut", "reqId":message["reqId"]}));
                }
                return Err("Renderer deadline exceeded".into());
            }
            Err(Wait::Stopped) => Err("Renderer stopped".into()),
            Ok(reply) => reply
                .map_err(|e| format!("Renderer stopped: {e}"))
                .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string())),
        };
        if result.is_err() {
            self.stop(&id);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(message: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_frame(&mut out, message).unwrap();
        out
    }

    fn replies(mut bytes: &[u8]) -> Vec<Value> {
        let mut out = Vec::new();
        while !bytes.is_empty() {
            out.push(serde_json::from_slice(&read_frame(&mut bytes).unwrap()).unwrap());
        }
        out
    }

    #[test]
    fn an_undecodable_request_fails_explicitly_and_the_worker_keeps_serving() {
        let render = br#"{"type":"render","reqId":3,"source":"flowchart LR\nA-->B","options":{"id":"p","config":{},"embedFonts":false}}"#;
        // A front-matter title mindmaps do not draw: rendered, with a warning.
        let titled = br#"{"type":"render","reqId":5,"source":"---\ntitle: T\n---\nmindmap\n  root","options":{"id":"p","config":{},"embedFonts":false}}"#;
        let input = [
            frame(b"{not json"),
            frame(br#"{"type":"render","reqId":1,"source":7,"options":{}}"#),
            frame(br#"{"type":"render","reqId":2,"source":"x","options":{"embedFonts":"yes"}}"#),
            frame(br#"{"type":"iconPack","reqId":4,"name":"fa"}"#),
            frame(br#"{"type":"init"}"#),
            frame(render),
            frame(titled),
        ]
        .concat();
        let mut out = Vec::new();
        let mut renderer = Renderer::new(zonks::fonts::default());
        serve(&mut renderer, input.as_slice(), &mut out).unwrap();
        let replies = replies(&out);
        let summary: Vec<_> = replies
            .iter()
            .map(|r| (r["type"].as_str().unwrap(), r["reqId"].as_u64()))
            .collect();
        assert_eq!(
            summary,
            [
                ("failed", None),
                ("failed", Some(1)),
                ("failed", Some(2)),
                ("iconPackFailed", Some(4)),
                ("initError", None),
                ("rendered", Some(3)),
                ("rendered", Some(5)),
            ]
        );
        assert_eq!(replies[5]["warnings"], json!([]));
        assert_eq!(replies[6]["warnings"][0]["kind"], "ignored-title");
        for reply in &replies[..4] {
            assert_eq!(reply["error"]["category"], "ConfigurationError", "{reply}");
        }
        // Invalid options read as the WebAssembly binding reads them.
        assert!(
            replies[2]["error"]["display"]
                .as_str()
                .unwrap()
                .starts_with("render options: "),
            "{}",
            replies[2]
        );
        assert!(
            replies[4]["message"]
                .as_str()
                .unwrap()
                .contains("fallbackFonts")
        );
    }

    /// A fake worker: answers each frame with itself after `delay`.
    fn echo(delay: Duration) -> mpsc::Sender<Job> {
        let (mut child_reads, parent_writes) = io::pipe().unwrap();
        let (parent_reads, mut child_writes) = io::pipe().unwrap();
        std::thread::spawn(move || {
            while let Ok(bytes) = read_frame(&mut child_reads) {
                std::thread::sleep(delay);
                if write_frame(&mut child_writes, &bytes).is_err() {
                    break;
                }
            }
        });
        connect(parent_writes, parent_reads)
    }

    fn submit(jobs: &mpsc::Sender<Job>, bytes: &[u8]) -> mpsc::Receiver<Progress> {
        let (send, progress) = mpsc::channel();
        // A closed connection drops the job: its progress reports `Stopped`.
        let _ = jobs.send((bytes.to_vec(), send));
        progress
    }

    #[test]
    fn the_deadline_counts_from_the_start_of_the_job_not_its_queue_time() {
        let jobs = echo(Duration::from_millis(300));
        let names = [b"a", b"b", b"c", b"d"];
        let queued = names.map(|name| submit(&jobs, name));
        // `d` waits 900 ms behind the others and takes 300 ms itself: past
        // the 700 ms limit only if its queue time counted.
        for (progress, expected) in queued.iter().zip(names) {
            assert_eq!(
                wait(progress, Duration::from_millis(700)).unwrap().unwrap(),
                expected
            );
        }
    }

    #[test]
    fn a_job_over_its_limit_times_out_and_a_closed_connection_stops() {
        let jobs = echo(Duration::from_millis(500));
        let slow = submit(&jobs, b"slow");
        assert_eq!(
            wait(&slow, Duration::from_millis(100)).unwrap_err(),
            Wait::TimedOut
        );
        // A worker that has exited: writing to it fails.
        let (child_reads, parent_writes) = io::pipe().unwrap();
        drop(child_reads);
        let jobs = connect(parent_writes, io::empty());
        let broken = submit(&jobs, b"x");
        assert!(wait(&broken, Duration::from_secs(1)).unwrap().is_err());
        let after = submit(&jobs, b"y");
        assert_eq!(
            wait(&after, Duration::from_secs(1)).unwrap_err(),
            Wait::Stopped
        );
    }
}

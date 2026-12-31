//! The reader talks only to the local VOICEVOX engine. Never forward a text
//! query to a proxy or redirect, or include the request URL in error messages.
use crate::pronunciation::{adjust_batchim, Part};
use crate::tuning::VoiceSettings;
use serde_json::Value;
use std::env;
use std::io::{ErrorKind, Read};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const ENGINE_ID: &str = "074fc39e-678b-4c13-8916-ffca8d505d1d";
const PORT: u16 = 50021;
const CANCELLED: &str = "재생이 취소됐습니다.";

pub fn find_engine() -> Option<PathBuf> {
    let roaming = env::var_os("APPDATA").map(PathBuf::from);
    let local = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    [
        roaming.map(|dir| {
            dir.join(format!(
                "voicevox/vvpp-engines/VOICEVOX_Engine+{ENGINE_ID}/run.exe"
            ))
        }),
        local
            .as_ref()
            .map(|dir| dir.join("Programs/VOICEVOX/vv-engine/run.exe")),
        local.map(|dir| dir.join("Programs/VOICEVOX/run.exe")),
    ]
    .into_iter()
    .flatten()
    .find(|path| path.is_file())
}

fn background(exe: &std::path::Path) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

fn request_error(err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(status, _) => format!("VOICEVOX 요청 실패 (HTTP {status})"),
        _ => "VOICEVOX와 연결이 끊겼습니다. 다시 시도해 주세요.".into(),
    }
}

fn read_json(response: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
    response
        .map_err(request_error)?
        .into_json()
        .map_err(|_| "VOICEVOX 응답을 읽지 못했습니다.".into())
}

pub struct Engine {
    addr: SocketAddr,
    http: ureq::Agent,
    owned: Option<Child>,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            addr: ([127, 0, 0, 1], PORT).into(),
            http: ureq::AgentBuilder::new()
                .redirects(0)
                .timeout_connect(Duration::from_secs(1))
                .timeout(Duration::from_secs(10))
                .build(),
            owned: None,
        }
    }

    fn ready(&self) -> Result<bool, String> {
        // A closed loopback port on Windows can time out before reporting
        // ConnectionRefused. Only a *connect* timeout means we may launch.
        match TcpStream::connect_timeout(&self.addr, Duration::from_millis(250)) {
            Ok(_) => {}
            Err(e) if matches!(e.kind(), ErrorKind::ConnectionRefused | ErrorKind::TimedOut) => {
                return Ok(false);
            }
            Err(_) => return Err("VOICEVOX 연결을 확인할 수 없습니다.".into()),
        }
        let url = format!("http://{}/engine_manifest", self.addr);
        // A freshly started engine can listen before serving its manifest.
        let manifest = match read_json(self.http.get(&url).timeout(Duration::from_secs(2)).call()) {
            Ok(manifest) => manifest,
            Err(_) if self.owned.is_some() => return Ok(false),
            Err(_) => return Err("50021 포트가 사용 중입니다. 잠시 후 다시 시도해 주세요.".into()),
        };
        if manifest["uuid"].as_str() != Some(ENGINE_ID) {
            return Err("50021 포트의 엔진이 VOICEVOX가 아닙니다.".into());
        }
        Ok(true)
    }

    pub fn connect(&mut self, cancel: &AtomicBool) -> Result<(), String> {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        if self.ready()? {
            return Ok(());
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        let is_running = self
            .owned
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)));
        if !is_running {
            let exe = find_engine()
                .ok_or("VOICEVOX를 찾지 못했습니다. 설치한 뒤 VOICEVOX를 실행해 주세요.")?;
            let child = background(&exe)
                .args(["--host", "127.0.0.1", "--port", &PORT.to_string()])
                .current_dir(exe.parent().unwrap())
                .spawn()
                .map_err(|_| "엔진을 시작하지 못했습니다. VOICEVOX를 직접 실행해 주세요.")?;
            self.owned = Some(child);
        }
        let deadline = Instant::now() + Duration::from_secs(120);
        while !cancel.load(Ordering::Relaxed) {
            if let Some(child) = self.owned.as_mut() {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    self.owned = None;
                    return Err(
                        "엔진이 시작 중 종료됐습니다. VOICEVOX를 직접 실행해 주세요.".into(),
                    );
                }
            }
            if self.ready()? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                self.shutdown();
                return Err("엔진 시작 시간이 초과됐습니다. 다시 시도해 주세요.".into());
            }
            thread::sleep(Duration::from_millis(150));
        }
        Err(CANCELLED.into())
    }

    pub fn voices(&self) -> Result<Value, String> {
        read_json(
            self.http
                .get(&format!("http://{}/speakers", self.addr))
                .call(),
        )
    }

    pub fn synthesize(
        &self,
        part: &Part,
        speaker: u32,
        settings: VoiceSettings,
        cancel: &AtomicBool,
    ) -> Result<Option<Vec<u8>>, String> {
        let speaker = speaker.to_string();
        let request = self
            .http
            .post(&format!("http://{}/audio_query", self.addr))
            .query("text", &part.kana)
            .query("speaker", &speaker);
        let Some(mut query) = cancellable(cancel, move || read_json(request.call()))? else {
            return Ok(None);
        };
        if query["accent_phrases"].as_array().is_none_or(Vec::is_empty) {
            return Ok(None);
        }
        adjust_batchim(&mut query, part);
        settings.apply(&mut query);
        let request = self
            .http
            .post(&format!("http://{}/synthesis", self.addr))
            .query("speaker", &speaker)
            .query(
                "enable_interrogative_upspeak",
                if settings.upspeak { "true" } else { "false" },
            )
            .timeout(Duration::from_secs(60));
        cancellable(cancel, move || {
            let mut wav = Vec::new();
            request
                .send_json(query)
                .map_err(request_error)?
                .into_reader()
                .read_to_end(&mut wav)
                .map_err(|_| "음성 데이터를 받지 못했습니다.".to_string())?;
            Ok(wav)
        })
    }

    pub fn shutdown(&mut self) {
        let Some(mut child) = self.owned.take() else {
            return;
        };
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        // The Windows engine starts a second process. Target only the tree
        // belonging to our retained Child, never all instances of run.exe.
        #[cfg(windows)]
        {
            let root = env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
            let taskkill = PathBuf::from(root).join("System32/taskkill.exe");
            let _ = background(&taskkill)
                .args(["/PID", &child.id().to_string(), "/T", "/F"])
                .status();
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ureq is blocking. On Stop, discard this request's channel so a late
// response can never play and closing the window needn't wait for synthesis.
fn cancellable<T: Send + 'static>(
    cancel: &AtomicBool,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<Option<T>, String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(work());
    });
    while !cancel.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(35)) {
            Ok(_) if cancel.load(Ordering::Relaxed) => break,
            Ok(result) => return result.map(Some),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => return Err("음성 합성이 중단됐습니다.".into()),
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_work_never_starts() {
        let cancel = AtomicBool::new(true);
        let mut engine = Engine::new();
        assert_eq!(engine.connect(&cancel), Err(CANCELLED.into()));
        assert!(engine.owned.is_none());
        assert_eq!(cancellable::<()>(&cancel, || panic!()), Ok(None));
    }

    #[test]
    fn cancelled_worker_cannot_return_late_audio() {
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let data = cancellable(&cancel, move || {
            flag.store(true, Ordering::Relaxed);
            Ok(vec![1, 2, 3])
        });
        assert_eq!(data, Ok(None));
    }
}

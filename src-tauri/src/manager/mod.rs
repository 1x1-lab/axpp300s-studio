mod analysis;
mod config_ops;
mod injection;
mod io;
mod queries;
mod safety;
mod shadow_sync;
mod tracker;
mod types;
mod worker;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tauri::{AppHandle, Emitter};

use crate::mock_device::{MockScenarioUpdate, MockTransport};
use crate::protocol::AxCommand;
use crate::storage::{load_config, save_config};
use crate::transport::{PowerTransport, SerialTransport};

pub use self::types::{
    AppSnapshot, ChartDisplaySettings, ConnectSyncSettings, ConnectionStatus, HwGuardPatch,
    PulseConfig, RampConfig, SafetyGuardConfig, ShadowOverrideOptions, ShadowOverrideResult,
    TelemetryPacket, ThemeMode, UiActionEvent,
};
use self::io::now_ms;
use self::safety::{
    validate_pulse_safety, validate_ramp_safety, validate_safety_for_command,
    validate_safety_for_raw_hex,
};
use self::types::{CommDiagnostics, InjectionStatus, SharedState, WorkerRequest};
use self::worker::worker_loop;

pub struct DeviceManager {
    pub(super) app: AppHandle,
    pub(super) shared: Arc<Mutex<SharedState>>,
    pub(super) tx: Mutex<Option<mpsc::Sender<WorkerRequest>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    stop_flag: Mutex<Option<Arc<AtomicBool>>>,
}

impl DeviceManager {
    pub fn new(app: AppHandle) -> Self {
        let cfg = load_config(&app);
        let initial_safety = cfg.safety.clone();
        let shared = Arc::new(Mutex::new(SharedState {
            connection: ConnectionStatus {
                connected: false,
                is_mock: false,
                port_name: cfg.last_port.clone(),
                baud_rate: cfg.last_baud,
                poll_hz: cfg.poll_hz.clamp(2, 20),
            },
            latest_telemetry: None,
            config: cfg,
            safety: initial_safety,
            injection: InjectionStatus::default(),
            telemetry_history: VecDeque::with_capacity(512),
            alert_history: VecDeque::with_capacity(64),
            hex_control_logs: VecDeque::with_capacity(128),
            hex_all_logs: VecDeque::with_capacity(128),
            diagnostics: CommDiagnostics::default(),
        }));
        Self {
            app,
            shared,
            tx: Mutex::new(None),
            worker: Mutex::new(None),
            stop_flag: Mutex::new(None),
        }
    }

    pub fn emit_ui_action(&self, action: UiActionEvent) {
        let _ = self.app.emit("ui-action", &action);
    }

    pub fn connect_serial(
        &self,
        port_name: String,
        baud_rate: u32,
    ) -> Result<ConnectionStatus, String> {
        self.disconnect();
        let transport = SerialTransport::open(&port_name, baud_rate)?;
        self.start_worker(Box::new(transport), Some(port_name), baud_rate, false)
    }

    pub fn connect_mock(&self) -> Result<ConnectionStatus, String> {
        self.disconnect();
        let transport = MockTransport::new();
        self.start_worker(
            Box::new(transport),
            Some("MOCK-PP300S".to_string()),
            115200,
            true,
        )
    }

    fn start_worker(
        &self,
        transport: Box<dyn PowerTransport>,
        port_name: Option<String>,
        baud_rate: u32,
        is_mock: bool,
    ) -> Result<ConnectionStatus, String> {
        let (req_tx, req_rx) = mpsc::channel::<WorkerRequest>();
        let stop_flag = Arc::new(AtomicBool::new(false));

        let (poll_hz, safety_init, status) = {
            let mut s = self.shared.lock().unwrap();
            s.connection = ConnectionStatus {
                connected: true,
                is_mock,
                port_name: port_name.clone(),
                baud_rate,
                poll_hz: s.connection.poll_hz.clamp(2, 20),
            };
            s.diagnostics = CommDiagnostics {
                connected_since_ms: Some(now_ms()),
                ..CommDiagnostics::default()
            };
            if !is_mock {
                s.config.last_port = port_name;
                s.config.last_baud = baud_rate;
                let _ = save_config(&self.app, &s.config);
            }
            (s.connection.poll_hz, s.safety.clone(), s.connection.clone())
        };

        let app_clone = self.app.clone();
        let shared_clone = Arc::clone(&self.shared);
        let stop_clone = Arc::clone(&stop_flag);

        let handle = thread::spawn(move || {
            worker_loop(
                app_clone,
                shared_clone,
                transport,
                req_rx,
                stop_clone,
                poll_hz,
                safety_init,
            );
        });

        *self.tx.lock().unwrap() = Some(req_tx);
        *self.worker.lock().unwrap() = Some(handle);
        *self.stop_flag.lock().unwrap() = Some(stop_flag);

        let _ = self.app.emit("connection-state", &status);
        Ok(status)
    }

    pub fn disconnect(&self) -> ConnectionStatus {
        if let Some(flag) = self.stop_flag.lock().unwrap().take() {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(tx) = self.tx.lock().unwrap().take() {
            let _ = tx.send(WorkerRequest::Shutdown);
        }
        if let Some(handle) = self.worker.lock().unwrap().take() {
            let _ = handle.join();
        }
        let status = {
            let mut s = self.shared.lock().unwrap();
            s.connection.connected = false;
            s.connection.is_mock = false;
            s.injection = InjectionStatus::default();
            s.connection.clone()
        };
        let _ = self.app.emit("connection-state", &status);
        let _ = self.app.emit("injection-state", InjectionStatus::default());
        status
    }

    fn worker_tx(&self) -> Result<mpsc::Sender<WorkerRequest>, String> {
        self.tx
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "尚未连接电源设备".to_string())
    }

    fn request_worker<T>(
        &self,
        timeout: Duration,
        timeout_msg: &str,
        build_req: impl FnOnce(mpsc::Sender<Result<T, String>>) -> WorkerRequest,
    ) -> Result<T, String> {
        let tx = self.worker_tx()?;
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(build_req(reply_tx))
            .map_err(|_| "设备通信线程已停止".to_string())?;
        reply_rx
            .recv_timeout(timeout)
            .map_err(|_| timeout_msg.to_string())?
    }

    pub fn send_command(&self, cmd: AxCommand) -> Result<(), String> {
        {
            let s = self.shared.lock().unwrap();
            validate_safety_for_command(&s.safety, &cmd)?;
        }
        self.request_worker(Duration::from_secs(3), "等待设备响应超时", |reply| {
            WorkerRequest::SendCommand { cmd, reply }
        })
    }

    pub fn emergency_stop(&self) -> Result<(), String> {
        self.request_worker(Duration::from_secs(2), "急停指令超时", |reply| {
            WorkerRequest::EmergencyStop { reply }
        })
    }

    pub fn send_raw_hex(&self, bytes: Vec<u8>, expect_ack: bool) -> Result<String, String> {
        {
            let s = self.shared.lock().unwrap();
            validate_safety_for_raw_hex(&s.safety, &bytes)?;
        }
        self.request_worker(Duration::from_secs(3), "发送原始帧超时", |reply| {
            WorkerRequest::SendRaw {
                bytes,
                expect_ack,
                reply,
            }
        })
    }

    pub fn reset_energy(&self) {
        {
            let mut s = self.shared.lock().unwrap();
            s.diagnostics.peak_current_ma = 0;
            s.diagnostics.peak_power_10mw = 0;
            s.diagnostics.min_resistance_ohm = None;
        }
        if let Some(tx) = self.tx.lock().unwrap().clone() {
            let _ = tx.send(WorkerRequest::ResetEnergy);
        }
    }

    pub fn start_pulse(&self, cfg: PulseConfig) -> Result<(), String> {
        {
            let s = self.shared.lock().unwrap();
            validate_pulse_safety(&s.safety, &cfg)?;
        }
        self.request_worker(Duration::from_secs(3), "启动脉冲烧机超时", |reply| {
            WorkerRequest::StartPulse { cfg, reply }
        })
    }

    pub fn start_ramp(&self, cfg: RampConfig) -> Result<(), String> {
        {
            let s = self.shared.lock().unwrap();
            validate_ramp_safety(&s.safety, &cfg)?;
        }
        self.request_worker(Duration::from_secs(3), "启动缓升探测超时", |reply| {
            WorkerRequest::StartRamp { cfg, reply }
        })
    }

    pub fn stop_injection(&self, turn_off: bool) {
        if let Some(tx) = self.tx.lock().unwrap().clone() {
            let _ = tx.send(WorkerRequest::StopInjection { turn_off });
        }
    }

    pub fn update_mock(&self, update: MockScenarioUpdate) -> Result<(), String> {
        let tx = self
            .tx
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "当前未连接模拟电源".to_string())?;
        tx.send(WorkerRequest::UpdateMock(update))
            .map_err(|_| "模拟电源线程未运行".to_string())
    }
}

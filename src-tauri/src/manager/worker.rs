use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use crate::protocol::AxCommand;
use crate::storage::SafetyGuardConfig;
use crate::transport::PowerTransport;

use super::injection::ActiveInjection;
use super::io::{
    emit_alert, poll_once, publish_injection, record_io_error, send_raw_frame, send_write_with_ack,
    update_shadow_after_cmd,
};
use super::safety::validate_safety_for_command;
use super::tracker::TelemetryTracker;
use super::types::{AlertKind, InjectionStatus, SharedState, WorkerRequest};

struct WorkerContext<'a> {
    app: &'a AppHandle,
    shared: &'a Arc<Mutex<SharedState>>,
    transport: &'a mut dyn PowerTransport,
    tracker: &'a mut TelemetryTracker,
    injection: &'a mut ActiveInjection,
    poll_hz: &'a mut u8,
    safety: &'a mut SafetyGuardConfig,
}

/// 返回 false 表示收到 Shutdown，需退出主循环
fn handle_request(ctx: &mut WorkerContext<'_>, req: WorkerRequest) -> bool {
    match req {
        WorkerRequest::EmergencyStop { reply } => {
            *ctx.injection = ActiveInjection::None;
            publish_injection(ctx.app, ctx.shared, InjectionStatus::default());
            let res = send_write_with_ack(
                ctx.app,
                ctx.shared,
                ctx.transport,
                &AxCommand::SetOutput(false),
            );
            ctx.tracker.reset_on_emergency_stop();
            let _ = reply.send(res);
        }
        WorkerRequest::SendCommand { cmd, reply } => {
            let res = validate_safety_for_command(ctx.safety, &cmd)
                .and_then(|_| send_write_with_ack(ctx.app, ctx.shared, ctx.transport, &cmd));
            if res.is_ok() {
                update_shadow_after_cmd(ctx.app, ctx.shared, &cmd);
            }
            let _ = reply.send(res);
        }
        WorkerRequest::SendRaw {
            bytes,
            expect_ack,
            reply,
        } => {
            let res = send_raw_frame(
                ctx.app,
                ctx.shared,
                ctx.transport,
                ctx.safety,
                &bytes,
                expect_ack,
            );
            let _ = reply.send(res);
        }
        WorkerRequest::UpdateSafety(cfg) => *ctx.safety = cfg,
        WorkerRequest::SetPollHz(hz) => *ctx.poll_hz = hz.clamp(2, 20),
        WorkerRequest::ResetEnergy => ctx.tracker.reset_energy(),
        WorkerRequest::StartPulse { cfg, reply } => {
            let res = ctx
                .injection
                .start_pulse(ctx.app, ctx.shared, ctx.transport, cfg);
            let _ = reply.send(res);
        }
        WorkerRequest::StartRamp { cfg, reply } => {
            let res = ctx
                .injection
                .start_ramp(ctx.app, ctx.shared, ctx.transport, cfg);
            let _ = reply.send(res);
        }
        WorkerRequest::StopInjection { turn_off } => {
            ctx.injection
                .stop(ctx.app, ctx.shared, ctx.transport, turn_off);
        }
        WorkerRequest::UpdateMock(update) => ctx.transport.update_mock(update),
        WorkerRequest::Shutdown => return false,
    }
    true
}

fn handle_disconnect_error(
    app: &AppHandle,
    shared: &Arc<Mutex<SharedState>>,
    err: &str,
) {
    emit_alert(
        app,
        shared,
        AlertKind::Disconnected,
        "串口连接异常断开",
        format!("连续通信失败（{err}），已断开连接。"),
    );
    let status = {
        let mut s = shared.lock().unwrap();
        s.connection.connected = false;
        s.connection.is_mock = false;
        s.injection = InjectionStatus::default();
        s.connection.clone()
    };
    let _ = app.emit("connection-state", &status);
    let _ = app.emit("injection-state", InjectionStatus::default());
}

pub(crate) fn worker_loop(
    app: AppHandle,
    shared: Arc<Mutex<SharedState>>,
    mut transport: Box<dyn PowerTransport>,
    req_rx: mpsc::Receiver<WorkerRequest>,
    stop_flag: Arc<AtomicBool>,
    mut poll_hz: u8,
    mut safety: SafetyGuardConfig,
) {
    let mut pending_queue: VecDeque<WorkerRequest> = VecDeque::new();
    let mut rx_ring: Vec<u8> = Vec::with_capacity(128);
    let mut last_poll = Instant::now() - Duration::from_secs(1);
    let mut tracker = TelemetryTracker::new();
    let mut consecutive_io_errors: u32 = 0;
    let mut injection = ActiveInjection::None;

    while !stop_flag.load(Ordering::SeqCst) {
        // 1. 排空请求通道，急停指令优先插队到队列头部
        while let Ok(req) = req_rx.try_recv() {
            match req {
                WorkerRequest::Shutdown => return,
                WorkerRequest::EmergencyStop { .. } => pending_queue.push_front(req),
                other => pending_queue.push_back(other),
            }
        }

        // 2. 处理队列中的所有待执行命令
        while let Some(req) = pending_queue.pop_front() {
            let mut ctx = WorkerContext {
                app: &app,
                shared: &shared,
                transport: transport.as_mut(),
                tracker: &mut tracker,
                injection: &mut injection,
                poll_hz: &mut poll_hz,
                safety: &mut safety,
            };
            if !handle_request(&mut ctx, req) {
                return;
            }
        }

        // 3. 推进 Rust 侧精准脉冲烧机 / 自动缓升任务
        injection.tick(&app, &shared, transport.as_mut(), &safety);

        // 4. 定时轮询 0xFF 遥测
        let poll_interval = Duration::from_millis((1000u64 / poll_hz.max(1) as u64).max(50));
        if last_poll.elapsed() >= poll_interval {
            last_poll = Instant::now();
            match poll_once(&app, &shared, transport.as_mut(), &mut rx_ring) {
                Ok(Some(raw)) => {
                    consecutive_io_errors = 0;
                    tracker.process_sample(
                        &app,
                        &shared,
                        transport.as_mut(),
                        &safety,
                        &mut injection,
                        raw,
                    );
                }
                Ok(None) => {}
                Err(e) => {
                    consecutive_io_errors += 1;
                    record_io_error(&shared, &e);
                    if consecutive_io_errors >= 3 {
                        handle_disconnect_error(&app, &shared, &e);
                        return;
                    }
                }
            }
        }

        thread::sleep(Duration::from_millis(12));
    }
}

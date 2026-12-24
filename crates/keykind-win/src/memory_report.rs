//! Development builds only: what each startup step costs in memory, measured without the keyboard hook.
//!
//! `keykind --memory-report` runs the steps of a normal start one after another and prints private bytes and working
//! set after each. It never installs the keyboard hook and never takes the single-instance mutex, so it can run next
//! to a running Keykind. Settings come from a folder in the temp directory, so the user's config.json isn't touched.
//! Options: `osk` also opens the on-screen keyboard (it shows for a moment without taking the focus) and times its
//! frames, `tray` adds a tray icon for a moment, `hardware` or `software` overrides the configured renderer, and
//! `candidates` compares the two ways of drawing without the graphics card (`candidate-software` or `candidate-warp` for
//! one of them). The flyout is only prepared, never shown:
//! showing it would take the focus.

use std::error::Error;
use std::path::Path;
use std::time::{Duration, Instant};

use keykind_core::compose::Compose;
use keykind_core::config;
use keykind_core::engine::{Engine, EngineConfig};
use keykind_core::keysym::Keysyms;
use keykind_core::recorder::{Event, Key, KeyEntry, Outcome, Recorder, CAPACITY};
use keykind_core::user_layouts;
use windows::core::w;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, PeekMessageW, RegisterClassW, TranslateMessage, MSG, PM_REMOVE,
    WINDOW_EX_STYLE, WNDCLASSW, WS_POPUP,
};

#[derive(Clone, Copy, Default)]
struct Memory {
    private: usize,
    working_set: usize,
    peak_working_set: usize,
}

fn memory() -> Memory {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    // SAFETY: the buffer has the size given in cb
    let _ = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(), counters.cb) };
    Memory { private: counters.PrivateUsage, working_set: counters.WorkingSetSize, peak_working_set: counters.PeakWorkingSetSize }
}

fn thread_count() -> usize {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32};
    let pid = std::process::id();
    let mut count = 0;
    // SAFETY: a snapshot handle that is closed at the end, and an entry with its size set
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else { return 0 };
        let mut entry = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut more = Thread32First(snapshot, &mut entry).is_ok();
        while more {
            if entry.th32OwnerProcessID == pid {
                count += 1;
            }
            more = Thread32Next(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    count
}

struct Report {
    last: Memory,
}

impl Report {
    fn new() -> Report {
        let last = memory();
        eprintln!("{:<52} {:>10} {:>10} {:>10} {:>10} {:>8}", "step", "private", "Î” private", "working", "Î” working", "threads");
        eprintln!("{:<52} {:>10} {:>10} {:>10} {:>10} {:>8}", "process baseline", kb(last.private), "", kb(last.working_set), "", thread_count());
        Report { last }
    }

    fn step(&mut self, name: &str) {
        let now = memory();
        let delta = |a: usize, b: usize| format!("{:+}", (a as i64 - b as i64) / 1024);
        eprintln!(
            "{:<52} {:>10} {:>10} {:>10} {:>10} {:>8}",
            name,
            kb(now.private),
            delta(now.private, self.last.private),
            kb(now.working_set),
            delta(now.working_set, self.last.working_set),
            thread_count()
        );
        self.last = now;
    }
}

fn kb(bytes: usize) -> String {
    (bytes / 1024).to_string()
}

/// Lets windows paint
fn pump(time: Duration) {
    let end = Instant::now() + time;
    let mut msg = MSG::default();
    while Instant::now() < end {
        // SAFETY: standard message handling
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub fn run(data_dir: &Path) -> Result<(), Box<dyn Error>> {
    let option = |name: &str| std::env::args().any(|arg| arg == name);
    eprintln!("Memory in KB. Each line is measured after its step; Î” is the change from the line before.");
    let mut report = Report::new();

    crate::app::init_com();
    report.step("COM (apartment)");

    let appdata = std::env::temp_dir().join("keykind-memory-report");
    std::fs::create_dir_all(&appdata)?;
    let loaded = config::load(data_dir, Some(&appdata), &config::Install::default())?;
    let config = loaded.config;
    crate::paint::use_configured_renderer(config.renderer);
    report.step(&format!("config.json + config.default.json ({:?} renderer)", crate::paint::renderer()));

    let keysymdef = std::fs::read_to_string(data_dir.join("keysymdef.h"))?;
    let keysyms = Keysyms::parse(&keysymdef);
    drop(keysymdef);
    report.step("keysymdef.h (Keysyms)");

    let compose_dirs = [data_dir.join("compose"), loaded.dir.join(user_layouts::COMPOSE_DIR)];
    let compose = Compose::load_dirs(&[&compose_dirs[0], &compose_dirs[1]], &keysyms)?;
    report.step(&format!("compose tables ({} entries)", compose.added_entries));

    let shipped = std::fs::read_to_string(data_dir.join("layouts.json"))?;
    let layouts = user_layouts::load(&shipped, &loaded.dir, &keysyms)?.layouts;
    drop(shipped);
    report.step(&format!("layouts.json ({} layouts)", layouts.len()));

    let engine_config = EngineConfig {
        filter_neo_modifiers: config.filter_neo_modifiers,
        enable_mod4_lock: config.enable_mod4_lock,
        mirror_key: config.mirror_key,
        mirror_map: config.mirror_map.clone(),
    };
    let engine = Engine::new(layouts, keysyms, compose, engine_config);
    report.step("engine");

    let layout_names: Vec<(String, keykind_core::layout::LayoutGroup)> = engine.layouts().iter().map(|layout| (layout.name.clone(), layout.group())).collect();
    let shared_layouts = engine.shared_layouts();

    // The hook thread: same stack as the real one, with the engine, the installed Windows layouts and a full key record
    let (ready, ready_receiver) = std::sync::mpsc::channel();
    let (go, go_receiver) = std::sync::mpsc::channel::<()>();
    let thread = std::thread::Builder::new().name("keykind-hook".into()).spawn(move || {
        let _engine = engine;
        let _ = ready.send(());
        // Like the real hook thread, which is the only one where activating each layout to read it does no harm
        let _ = go_receiver.recv();
        let _native = crate::native::NativeLayouts::load_installed();
        let _ = ready.send(());
        let _ = go_receiver.recv();
    })?;
    ready_receiver.recv()?;
    report.step("hook thread (default stack, no hook)");
    go.send(())?;
    ready_receiver.recv()?;
    report.step("installed Windows layouts (NativeLayouts)");

    let mut recorder = Recorder::default();
    let entry = KeyEntry { key: Key::Letter, down: true, injected: false, outcome: Outcome::Passed, waited_ms: 0, took_us: 10, held: 0, layer: 1 };
    for i in 0..CAPACITY as u64 {
        recorder.record(i, Event::Key(entry));
    }
    report.step(&format!("key record full ({CAPACITY} events)"));

    // SAFETY: the class is registered with a valid window procedure before the window is created
    let hwnd = unsafe {
        unsafe extern "system" fn proc(hwnd: windows::Win32::Foundation::HWND, msg: u32, wparam: windows::Win32::Foundation::WPARAM, lparam: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
            // SAFETY: passes the unchanged arguments on
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("KeykindMemoryReport"), ..Default::default() };
        RegisterClassW(&class);
        CreateWindowExW(WINDOW_EX_STYLE(0), w!("KeykindMemoryReport"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None)?
    };
    report.step("hidden main window");

    let icons = crate::tray::TrayIcons::load();
    let mut tray = crate::tray::TrayIcon::new(hwnd, 0x1000, icons.as_ref().map(|i| i.get(crate::tray::TrayState::Active)).unwrap_or_default());
    if option("tray") {
        tray.show();
        report.step("tray icons + tray icon shown");
    } else {
        report.step("tray icons (not shown, add \"tray\")");
    }

    {
        use windows::Win32::Graphics::Direct2D::{D2D1CreateFactory, ID2D1Factory, D2D1_FACTORY_TYPE_SINGLE_THREADED};
        use windows::Win32::Graphics::DirectWrite::{DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED};
        // SAFETY: plain factory creation
        let factories = unsafe { (D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?, DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)?) };
        report.step("Direct2D + DirectWrite factories");
        drop(factories);
    }

    // Each alone too: both use the WARP rasterizer, so the second one measured finds it loaded
    let (software, warp) = (option("candidates") || option("candidate-software"), option("candidates") || option("candidate-warp"));
    if software || warp {
        candidates_experiment(&mut report, software, warp)?;
    }

    let data = crate::startup::preview_flyout_data(&config, layout_names, None, option);
    let started = Instant::now();
    crate::flyout::prepare(hwnd, data.clone());
    let prepare_ms = started.elapsed().as_millis();
    report.step(&format!("flyout prepared (hidden, {prepare_ms} ms)"));

    // Experiments: what the hidden flyout keeps, and what drawing it again costs
    crate::flyout::debug_surface(false);
    pump(Duration::from_millis(200));
    report.step("  experiment: flyout surface released");
    let started = Instant::now();
    crate::flyout::debug_surface(true);
    let redraw_ms = started.elapsed().as_millis();
    report.step(&format!("  experiment: flyout drawn again ({redraw_ms} ms)"));
    let timing = per_frame(30, || {
        crate::flyout::debug_surface(true);
        Ok(())
    })?;
    report.step(&format!("  experiment: flyout redrawn, {timing}"));

    if option("osk") {
        let osk_setup = crate::osk::OskSetup {
            layouts: shared_layouts,
            options: config.osk.options.clone(),
            appearance: config.osk.appearance,
            language: config.language,
            mirror_key: config.mirror_key,
            mirror_map: std::sync::Arc::new(config.mirror_map.clone()),
            window_file: None,
            opacity: config.osk.opacity,
            evade_hotkey: "M3+F2".to_string(),
        };
        let state = crate::osk::OskState {
            layout: Some(0),
            layer: 1,
            capslock: false,
            mod4_lock: false,
            pressed: Default::default(),
            one_handed: false,
            mirroring: false,
        };
        crate::osk::toggle(&osk_setup, state);
        pump(Duration::from_millis(800));
        report.step("on-screen keyboard shown");
        // Frames halfway through a layer cross-fade, which redraws at 60 frames per second
        let (cpu, frames) = (process_cpu(), 120);
        if let Some(took) = crate::osk::debug_draw_frames(frames) {
            let cpu = process_cpu() - cpu;
            let ms = |d: Duration| d.as_secs_f64() * 1000.0 / f64::from(frames);
            report.step(&format!("  keyboard cross-fade: {:.2} ms/frame, CPU {:.2} ms/frame", ms(took), ms(cpu)));
        }
        crate::osk::toggle(&osk_setup, state);
        pump(Duration::from_millis(500));
        report.step("on-screen keyboard hidden again");
        crate::osk::debug_release_surface(false);
        pump(Duration::from_millis(300));
        report.step("  experiment: hidden keyboard's surface released");
    } else {
        drop(shared_layouts);
    }

    pump(Duration::from_millis(200));
    report.step("after a moment");
    crate::app::trim_memory();
    report.step("heap trimmed (HeapOptimizeResources)");

    // Experiment: does Windows give the graphics driver's memory back once nothing uses Direct2D anymore?
    crate::osk::debug_release_surface(true);
    pump(Duration::from_millis(500));
    report.step("  experiment: on-screen keyboard's Direct2D objects released");
    crate::flyout::debug_drop();
    crate::paint::debug_drop_factories();
    pump(Duration::from_millis(500));
    report.step("  experiment: flyout and factories released too");
    crate::app::trim_memory();
    report.step("  experiment: heap trimmed again");

    let peak = memory().peak_working_set;
    eprintln!("peak working set {} KB", peak / 1024);

    drop(tray);
    drop(recorder);
    let _ = go.send(());
    let _ = thread.join();
    Ok(())
}

/// Processor time of the whole process so far (user and kernel, all threads)
pub fn process_cpu() -> Duration {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetProcessTimes;
    let (mut creation, mut exit, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: four valid out pointers
    let _ = unsafe { GetProcessTimes(GetCurrentProcess(), &mut creation, &mut exit, &mut kernel, &mut user) };
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

/// Per frame: wall time and processor time over `frames` calls of `frame`
fn per_frame(frames: u32, mut frame: impl FnMut() -> windows::core::Result<()>) -> windows::core::Result<String> {
    let (cpu, started) = (process_cpu(), Instant::now());
    for _ in 0..frames {
        frame()?;
    }
    let (wall, cpu) = (started.elapsed(), process_cpu() - cpu);
    Ok(format!("{:.2} ms/frame, CPU {:.2} ms/frame", wall.as_secs_f64() * 1000.0 / f64::from(frames), cpu.as_secs_f64() * 1000.0 / f64::from(frames)))
}

/// Size of the sample frame: about the on-screen keyboard's at 48 pixels per key
const SAMPLE: (u32, u32) = (800, 340);

/// A frame like the on-screen keyboard's: 70 bordered rounded keys with a label each, on a transparent background
unsafe fn draw_sample(rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget, format: &windows::Win32::Graphics::DirectWrite::IDWriteTextFormat) -> windows::core::Result<()> {
    use keykind_core::osk::Rgba;
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    // SAFETY: called between BeginDraw and EndDraw
    unsafe {
        rt.Clear(Some(&crate::paint::color(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })));
        for i in 0..70 {
            let (x, y) = (8.0 + 52.0 * (i % 15) as f32, 40.0 + 52.0 * (i / 15) as f32);
            let rect = D2D_RECT_F { left: x, top: y, right: x + 48.0, bottom: y + 48.0 };
            crate::paint::rounded(rt, rect, 6.0, Rgba { r: 0.3, g: 0.5, b: 0.9, a: 0.9 }, Some(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.2 }))?;
            crate::paint::label(rt, format, "Ã¤", rect, Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 })?;
        }
    }
    Ok(())
}

/// The two ways of drawing without the graphics card, with the same keyboard-like frame: a software render target for a
/// hidden window (what Keykind uses), and Direct2D on a Direct3D WARP device into an offscreen bitmap. WARP would also
/// need a DirectComposition swap chain to show anything with transparency, so its numbers are a lower bound.
fn candidates_experiment(report: &mut Report, software: bool, warp: bool) -> Result<(), Box<dyn Error>> {
    use std::mem::ManuallyDrop;
    use windows::core::Interface;
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_SIZE_U};
    use windows::Win32::Graphics::Direct2D::{
        D2D1CreateFactory, ID2D1Factory1, ID2D1RenderTarget, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
        D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE,
        D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    };
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_QUERY_DESC, D3D11_QUERY_EVENT, D3D11_SDK_VERSION,
    };
    use windows::Win32::Graphics::DirectWrite::{DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;

    let size = D2D_SIZE_U { width: SAMPLE.0, height: SAMPLE.1 };
    let (d2d, dwrite) = crate::paint::factories()?;
    // SAFETY: plain DirectWrite call
    let format = unsafe { dwrite.CreateTextFormat(w!("Segoe UI"), None, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 20.0, w!(""))? };
    report.step("  candidates: text format");

    // SAFETY: a hidden window of our own and a render target for it, drawn between BeginDraw and EndDraw
    if software { unsafe {
        let started = Instant::now();
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("KeykindMemoryReport"), None, WS_POPUP, 0, 0, SAMPLE.0 as i32, SAMPLE.1 as i32, None, None, None, None)?;
        let properties = windows::Win32::Graphics::Direct2D::D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, ..crate::paint::target_properties() };
        let hwnd_properties = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd, pixelSize: size, presentOptions: D2D1_PRESENT_OPTIONS_NONE };
        let target = d2d.CreateHwndRenderTarget(&properties, &hwnd_properties)?;
        let frame = || {
            target.BeginDraw();
            draw_sample(&target, &format)?;
            target.EndDraw(None, None)
        };
        frame()?;
        report.step(&format!("  candidates: software target, first frame ({} ms)", started.elapsed().as_millis()));
        let timing = per_frame(60, frame)?;
        report.step(&format!("  candidates: software target, {timing}"));
        drop(target);
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
        report.step("  candidates: software target released");
    } }

    // SAFETY: device creation with valid out pointers; drawing between BeginDraw and EndDraw
    if warp { unsafe {
        let started = Instant::now();
        let mut device: Option<ID3D11Device> = None;
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, None)?;
        let device = device.ok_or("no WARP device")?;
        report.step(&format!("  candidates: Direct3D 11 WARP device ({} ms)", started.elapsed().as_millis()));
        let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let context = factory.CreateDevice(&device.cast::<IDXGIDevice>()?)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let bitmap_properties = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            colorContext: ManuallyDrop::new(None),
        };
        let bitmap = context.CreateBitmap(size, None, 0, &bitmap_properties)?;
        context.SetTarget(&bitmap);
        let rt: ID2D1RenderTarget = context.cast()?;
        // WARP draws on its own threads: each frame waits for them, so the times are complete
        let immediate = device.GetImmediateContext()?;
        let mut query = None;
        device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut query))?;
        let query = query.ok_or("no query")?;
        let frame = || {
            rt.BeginDraw();
            draw_sample(&rt, &format)?;
            rt.EndDraw(None, None)?;
            immediate.End(&query);
            let mut done = windows::core::BOOL(0);
            while !done.as_bool() {
                immediate.GetData(&query, Some((&raw mut done).cast()), size_of::<windows::core::BOOL>() as u32, 0)?;
            }
            Ok(())
        };
        frame()?;
        report.step(&format!("  candidates: WARP device context, first frame ({} ms)", started.elapsed().as_millis()));
        let timing = per_frame(60, frame)?;
        report.step(&format!("  candidates: WARP, {timing}"));
        drop((rt, bitmap, context, factory, query, immediate, device));
        pump(Duration::from_millis(300));
        report.step("  candidates: WARP released");
    } }
    Ok(())
}

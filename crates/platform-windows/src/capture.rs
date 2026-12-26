//! Screen capture through Windows.Graphics.Capture, with DXGI Desktop
//! Duplication when that is not available.

use std::{
    collections::{HashMap, HashSet},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use sky_platform::{Capture, Display, Frame, PlatformError, Rect, Result, WindowId};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{HMODULE, HWND, LPARAM, RECT},
        Graphics::{
            Direct3D::{
                D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN,
                D3D_DRIVER_TYPE_WARP,
            },
            Direct3D11::{
                D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
                D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
                ID3D11Texture2D,
            },
            Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Dxgi::{
                Common::{DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED},
                CreateDXGIFactory1, DXGI_OUTDUPL_FRAME_INFO, IDXGIAdapter, IDXGIDevice,
                IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication, IDXGIResource,
            },
            Gdi::{
                EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
            },
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{IsIconic, MONITORINFOF_PRIMARY, SW_SHOWNOACTIVATE, ShowWindow},
        },
    },
    core::{BOOL, IInspectable, Interface, factory},
};

use crate::{failed, open_windows, worker::Worker};

const ACTION: &str = "Screen capture";
const FRAME_TIMEOUT: Duration = Duration::from_secs(2);

pub struct ScreenCapture {
    worker: Worker<Option<Gpu>>,
}

/// The graphics device, kept between captures because creating one is slow.
struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
}

impl ScreenCapture {
    pub fn start() -> Self {
        Self {
            worker: Worker::start(ACTION),
        }
    }
}

impl Capture for ScreenCapture {
    fn displays(&self) -> Result<Vec<Display>> {
        monitors().into_iter().map(describe).collect()
    }

    fn capture(&self, display: &Display) -> Result<Frame> {
        let id = display.id;
        // Its size may have changed since it was listed.
        let display = describe(handle(id))?;
        // Looked up before and after, in case a window opens or moves meanwhile.
        let bounds = display.bounds;
        let mut before = open_windows::scene(bounds)?;
        if !before.wait.is_zero() {
            thread::sleep(before.wait);
            before = open_windows::scene(bounds)?;
        }
        let mut frame = self.worker.run(FRAME_TIMEOUT * 3, move |gpu| {
            let monitor = handle(id);
            match capture_with(gpu, Source::Display(monitor), &display) {
                Ok(frame) => Ok(frame),
                Err(error) => {
                    // The device is lost after sleep or a driver update.
                    *gpu = None;
                    tracing::warn!(%error, "trying Desktop Duplication instead");
                    duplicate(monitor, display).map_err(|_| error)
                }
            }
        })?;
        let after = open_windows::scene(bounds)?;
        let windows: HashSet<_> = before.windows().chain(after.windows()).collect();
        let mut pictures = HashMap::new();
        for window in windows {
            match self.capture_window(WindowId(window)) {
                Ok(picture) => {
                    pictures.insert(window, picture);
                }
                Err(error) => tracing::debug!(%error, "a part of the picture stays black"),
            }
        }
        // Only what may be seen both times is left.
        frame.show_only(&before.parts, &pictures);
        frame.show_only(&after.parts, &pictures);
        Ok(frame)
    }

    fn capture_window(&self, window: WindowId) -> Result<Frame> {
        if open_windows::is_hidden(open_windows::handle(window)) {
            return Err(PlatformError::NoWindow);
        }
        self.worker.run(FRAME_TIMEOUT * 3, move |gpu| {
            let handle = open_windows::handle(window);
            // SAFETY: an invalid window makes both fail.
            unsafe {
                // There is no picture of a minimised window.
                if IsIconic(handle).as_bool() {
                    // Returns whether it was visible before.
                    let _ = ShowWindow(handle, SW_SHOWNOACTIVATE);
                }
            }
            let display = Display {
                id: window.0,
                name: open_windows::title(handle),
                bounds: visible_bounds(handle)?,
                scale: 1.0,
                primary: false,
            };
            capture_with(gpu, Source::Window(handle), &display).inspect_err(|_| *gpu = None)
        })
    }
}

#[derive(Clone, Copy)]
enum Source {
    Display(HMONITOR),
    Window(HWND),
}

/// Without the invisible border that Windows counts as part of a window.
fn visible_bounds(window: HWND) -> Result<Rect> {
    let mut area = RECT::default();
    // SAFETY: the size passed is the size of `area`.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut area).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .map_err(|_| PlatformError::NoWindow)?;
    Ok(Rect::new(
        area.left.into(),
        area.top.into(),
        (area.right - area.left).into(),
        (area.bottom - area.top).into(),
    ))
}

/// Displays are numbered by their Windows handle.
fn handle(id: u64) -> HMONITOR {
    HMONITOR(id as usize as *mut _)
}

fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector passed below, borrowed for the whole
        // call and used by no one else.
        unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }

    let mut list = Vec::new();
    // SAFETY: `add` has the right signature and `list` outlives the call.
    let listed = unsafe {
        EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize)).as_bool()
    };
    if !listed {
        tracing::warn!("Windows did not list every display");
    }
    list
}

fn describe(monitor: HMONITOR) -> Result<Display> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `cbSize` tells Windows this is the larger structure, which
    // starts with a MONITORINFO.
    let known = unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) };
    if !known.as_bool() {
        return Err(PlatformError::DisplayGone);
    }

    let (mut dpi, mut same) = (96, 96);
    // SAFETY: both numbers outlive the call. They stay at 96 if it fails.
    if let Err(error) =
        unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut dpi, &raw mut same) }
    {
        tracing::warn!(%error, "could not read the display scaling");
    }

    let RECT {
        left,
        top,
        right,
        bottom,
    } = info.monitorInfo.rcMonitor;
    let name = String::from_utf16_lossy(&info.szDevice);
    let number = name
        .trim_end_matches('\0')
        .trim_start_matches(|character: char| !character.is_ascii_digit());
    Ok(Display {
        id: monitor.0 as usize as u64,
        name: format!("Display {number}"),
        bounds: Rect::new(
            left.into(),
            top.into(),
            (right - left).into(),
            (bottom - top).into(),
        ),
        scale: f64::from(dpi) / 96.0,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}

fn create_device(
    adapter: Option<&IDXGIAdapter>,
    driver: D3D_DRIVER_TYPE,
) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    // SAFETY: both outputs outlive the call.
    unsafe {
        D3D11CreateDevice(
            adapter,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&raw mut device),
            None,
            Some(&raw mut context),
        )?;
    }
    device
        .zip(context)
        .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_POINTER))
}

impl Gpu {
    fn new() -> windows::core::Result<Self> {
        let (device, context) = create_device(None, D3D_DRIVER_TYPE_HARDWARE)
            // Windows' own software renderer, for PCs without a usable GPU.
            .or_else(|_| create_device(None, D3D_DRIVER_TYPE_WARP))?;
        // SAFETY: the device is valid.
        let winrt =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)? }
                .cast()?;
        Ok(Self {
            device,
            context,
            winrt,
        })
    }
}

fn capture_with(gpu: &mut Option<Gpu>, source: Source, display: &Display) -> Result<Frame> {
    let gpu = match gpu {
        Some(gpu) => gpu,
        None => gpu.insert(Gpu::new().map_err(failed(ACTION))?),
    };
    let texture = next_frame(gpu, source)?;
    read(&gpu.device, &gpu.context, &texture, display.clone())
}

fn next_frame(gpu: &Gpu, source: Source) -> Result<ID3D11Texture2D> {
    let start = || -> windows::core::Result<_> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: Windows reports an error if the display or window is gone.
        let item: GraphicsCaptureItem = unsafe {
            match source {
                Source::Display(monitor) => interop.CreateForMonitor(monitor)?,
                Source::Window(window) => interop.CreateForWindow(window)?,
            }
        };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &gpu.winrt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            1,
            item.Size()?,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        session.SetIsCursorCaptureEnabled(false)?;
        // Windows 10 cannot hide the yellow border, and says so here.
        if let Err(error) = session.SetIsBorderRequired(false) {
            tracing::debug!(%error, "the capture border stays visible");
        }
        Ok((pool, session))
    };
    let (pool, session) = start().map_err(failed(ACTION))?;
    let texture = wait_for_frame(&pool, &session);
    for closed in [session.Close(), pool.Close()] {
        if let Err(error) = closed {
            tracing::warn!(%error, "could not end the capture");
        }
    }
    texture
}

fn wait_for_frame(
    pool: &Direct3D11CaptureFramePool,
    session: &GraphicsCaptureSession,
) -> Result<ID3D11Texture2D> {
    let (arrived, wait) = mpsc::channel();
    let handler =
        TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |_, _| {
            // Later frames are not needed.
            let _ = arrived.send(());
            Ok(())
        });
    pool.FrameArrived(&handler).map_err(failed(ACTION))?;
    session.StartCapture().map_err(failed(ACTION))?;
    wait.recv_timeout(FRAME_TIMEOUT)
        .map_err(|_| PlatformError::TimedOut(ACTION))?;

    let texture = || -> windows::core::Result<ID3D11Texture2D> {
        let access: IDirect3DDxgiInterfaceAccess = pool.TryGetNextFrame()?.Surface()?.cast()?;
        // SAFETY: the surface is a Direct3D 11 texture.
        unsafe { access.GetInterface() }
    };
    texture().map_err(failed(ACTION))
}

/// Copies a texture from the graphics card into memory.
fn read(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    texture: &ID3D11Texture2D,
    display: Display,
) -> Result<Frame> {
    let mut description = D3D11_TEXTURE2D_DESC::default();
    let mut copy = None;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();

    // SAFETY: every output outlives its call, and the copy has the same size
    // and format as the original.
    let copy = unsafe {
        texture.GetDesc(&raw mut description);
        description.Usage = D3D11_USAGE_STAGING;
        description.BindFlags = 0;
        description.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        description.MiscFlags = 0;
        device
            .CreateTexture2D(&raw const description, None, Some(&raw mut copy))
            .map_err(failed(ACTION))?;
        let copy: ID3D11Texture2D =
            copy.ok_or_else(|| PlatformError::system(ACTION, "no memory was given"))?;
        context.CopyResource(&copy, texture);
        context
            .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&raw mut mapped))
            .map_err(failed(ACTION))?;
        copy
    };

    let (width, height) = (description.Width, description.Height);
    let stride = mapped.RowPitch as usize;
    // The last row may end without padding.
    let length = stride * (height as usize).saturating_sub(1) + width as usize * 4;
    // SAFETY: Windows mapped `height` rows of `stride` bytes, and they stay
    // mapped until Unmap below.
    let bytes = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), length) };
    let frame = Frame::from_bgra(display, width, height, stride, bytes);
    // SAFETY: mapped above, and `bytes` is not used again.
    unsafe { context.Unmap(&copy, 0) };
    frame
}

fn duplicate(monitor: HMONITOR, display: Display) -> Result<Frame> {
    let (device, context, duplication) = start_duplication(monitor)?;
    let deadline = Instant::now() + FRAME_TIMEOUT;
    while Instant::now() < deadline {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        // SAFETY: both outputs outlive the call.
        let acquired =
            unsafe { duplication.AcquireNextFrame(100, &raw mut info, &raw mut resource) };
        if acquired.is_err() {
            continue;
        }
        let texture = resource.and_then(|resource| resource.cast::<ID3D11Texture2D>().ok());
        // Frames that only moved the pointer carry no picture.
        let frame = texture
            .filter(|_| info.LastPresentTime != 0)
            .map(|texture| read(&device, &context, &texture, display.clone()));
        // SAFETY: a frame was acquired above.
        if let Err(error) = unsafe { duplication.ReleaseFrame() } {
            tracing::warn!(%error, "could not release a frame");
        }
        if let Some(frame) = frame {
            return frame;
        }
    }
    Err(PlatformError::TimedOut(ACTION))
}

fn start_duplication(
    monitor: HMONITOR,
) -> Result<(ID3D11Device, ID3D11DeviceContext, IDXGIOutputDuplication)> {
    // SAFETY: the calls below take no pointers of ours.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(failed(ACTION))?;
        for adapter in (0..).map_while(|index| factory.EnumAdapters1(index).ok()) {
            for output in (0..).map_while(|index| adapter.EnumOutputs(index).ok()) {
                let description = output.GetDesc().map_err(failed(ACTION))?;
                if description.Monitor != monitor {
                    continue;
                }
                if ![DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED]
                    .contains(&description.Rotation)
                {
                    return Err(PlatformError::system(ACTION, "the display is rotated"));
                }
                let start = || -> windows::core::Result<_> {
                    let (device, context) =
                        create_device(Some(&adapter.cast()?), D3D_DRIVER_TYPE_UNKNOWN)?;
                    let duplication = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
                    Ok((device, context, duplication))
                };
                return start().map_err(failed(ACTION));
            }
        }
    }
    Err(PlatformError::DisplayGone)
}

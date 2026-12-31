//! Keep winit's DPI resize out of the native window move loop.
//! Windows can pick the other monitor again as soon as the window shrinks.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::Cell;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetClientRect, GetWindowLongW, GetWindowRect, IsIconic, IsZoomed, SendMessageW,
            GWL_EXSTYLE, GWL_STYLE, MINMAXINFO, SWP_NOSIZE, WINDOWPOS, WINDOW_EX_STYLE,
            WINDOW_STYLE, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_GETDPISCALEDSIZE,
            WM_GETMINMAXINFO, WM_MOVING, WM_NCDESTROY, WM_SIZING, WM_WINDOWPOSCHANGING,
        },
    },
};

pub const MIN_SIZE: [f32; 2] = [784., 520.];

pub fn install(cc: &eframe::CreationContext<'_>) {
    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    // The only subclassed window is the main viewport on this UI thread.
    unsafe {
        let _ = SetWindowSubclass(HWND(win.hwnd.get()), Some(window_proc), 1, 0);
    }
}

#[derive(Clone, Copy, Default)]
struct Drag {
    start: u32,
    client: Option<(i32, i32)>,
    deferred: bool,
}

thread_local! {
    static DRAG: Cell<Drag> = Cell::default();
    static DROP_SIZE: Cell<Option<(i32,i32)>> = const { Cell::new(None) };
}

fn scaled(size: i32, from: u32, to: u32) -> i32 {
    (f64::from(size) * f64::from(to) / f64::from(from)).round() as i32
}

fn on_drop(mut rect: RECT, (width, height): (i32, i32)) -> RECT {
    // Keep the horizontal centre on the same screen and the title bar at the same height.
    rect.left += (rect.right - rect.left - width) / 2;
    rect.right = rect.left + width;
    rect.bottom = rect.top + height;
    rect
}

unsafe fn outer_size(
    hwnd: HWND,
    (width, height): (i32, i32),
    from: u32,
    dpi: u32,
) -> Option<(i32, i32)> {
    let mut rect = RECT {
        right: scaled(width, from, dpi),
        bottom: scaled(height, from, dpi),
        ..RECT::default()
    };
    let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
    let ex = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
    AdjustWindowRectExForDpi(&mut rect, style, false, ex, dpi).ok()?;
    Some((rect.right - rect.left, rect.bottom - rect.top))
}

unsafe fn finish_move(hwnd: HWND, drag: Drag) {
    if !drag.deferred || drag.start == 0 {
        return;
    }
    let dpi = GetDpiForWindow(hwnd);
    let mut rect = RECT::default();
    if dpi == 0 || dpi == drag.start || GetWindowRect(hwnd, &mut rect).is_err() {
        return;
    }
    // Windows has already changed the thickness of the frame. Scaling the
    // current client area would lose a few pixels on each round trip.
    let size = if IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        None
    } else {
        drag.client
            .and_then(|client| outer_size(hwnd, client, drag.start, dpi))
    };
    let mut target = size.map_or(rect, |s| on_drop(rect, s));
    DROP_SIZE.set(size);
    // winit needs one ScaleFactorChanged event, after its native move flag clears.
    // The original message's RECT has expired. Only send the new one synchronously.
    SendMessageW(
        hwnd,
        WM_DPICHANGED,
        WPARAM((dpi | (dpi << 16)) as usize),
        LPARAM(std::ptr::addr_of_mut!(target) as isize),
    );
    DROP_SIZE.set(None);
}

unsafe fn minimum(hwnd: HWND, limits: &mut MINMAXINFO) {
    // The startup viewport minimum is cached in physical pixels by egui-winit.
    let drag = DRAG.get();
    let dpi = if drag.client.is_some() {
        drag.start
    } else {
        GetDpiForWindow(hwnd)
    };
    if dpi == 0 {
        return;
    }
    let size = (MIN_SIZE[0] as i32, MIN_SIZE[1] as i32);
    if let Some((width, height)) = outer_size(hwnd, size, 96, dpi) {
        limits.ptMinTrackSize.x = width;
        limits.ptMinTrackSize.y = height;
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    let mut drag = DRAG.get();
    match msg {
        WM_ENTERSIZEMOVE => DRAG.set(Drag {
            start: GetDpiForWindow(hwnd),
            ..Drag::default()
        }),
        WM_MOVING if drag.client.is_none() && drag.start != 0 => {
            let mut rect = RECT::default();
            if GetClientRect(hwnd, &mut rect).is_ok() {
                drag.client = Some((rect.right, rect.bottom));
                DRAG.set(drag);
            }
        }
        WM_WINDOWPOSCHANGING if lp.0 != 0 && DROP_SIZE.get().is_some() => {
            // Correct winit's single SetWindowPos in place, before Windows draws it.
            let pos = &mut *(lp.0 as *mut WINDOWPOS);
            if !pos.flags.contains(SWP_NOSIZE) {
                if let Some((width, height)) = DROP_SIZE.take() {
                    pos.cx = width;
                    pos.cy = height;
                }
            }
        }
        WM_SIZING => DRAG.set(Drag::default()),
        WM_GETDPISCALEDSIZE if drag.client.is_some() => return LRESULT(1),
        WM_DPICHANGED if drag.client.is_some() => {
            drag.deferred = true;
            DRAG.set(drag);
            return LRESULT(0);
        }
        WM_EXITSIZEMOVE => {
            DRAG.set(Drag::default());
            let result = DefSubclassProc(hwnd, msg, wp, lp);
            finish_move(hwnd, drag);
            return result;
        }
        WM_GETMINMAXINFO if lp.0 != 0 => {
            let result = DefSubclassProc(hwnd, msg, wp, lp);
            minimum(hwnd, &mut *(lp.0 as *mut MINMAXINFO));
            return result;
        }
        WM_NCDESTROY => {
            DRAG.set(Drag::default());
            let _ = RemoveWindowSubclass(hwnd, Some(window_proc), id);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_window_roundtrips_between_125_and_100_percent() {
        let (mut w, mut h) = (1240, 833);
        for _ in 0..20 {
            w = scaled(w, 120, 96);
            h = scaled(h, 120, 96);
            assert_eq!((w, h), (992, 666));
            w = scaled(w, 96, 120);
            h = scaled(h, 96, 120);
            assert_eq!((w, h), (1240, 833));
        }
    }

    #[test]
    fn dropping_near_seam_keeps_centre_and_title_bar_in_place() {
        let old = RECT {
            left: -630,
            top: 80,
            right: 628,
            bottom: 960,
        };
        let small = on_drop(old, (1008, 705));
        assert_eq!(
            (small.left, small.right, small.top, small.bottom),
            (-505, 503, 80, 785)
        );
        assert_eq!(on_drop(small, (1258, 880)), old);
    }

    #[test]
    fn minimum_client_size_tracks_monitor_scale() {
        for (dpi, w, h) in [
            (96, 784, 520),
            (120, 980, 650),
            (144, 1176, 780),
            (192, 1568, 1040),
        ] {
            assert_eq!(scaled(MIN_SIZE[0] as i32, 96, dpi), w);
            assert_eq!(scaled(MIN_SIZE[1] as i32, 96, dpi), h);
        }
    }
}

//! Native Win32 display window & direct mouse/touch/scroll input.
//! Features: DPI-aware crisp rendering, HALFTONE filtering, aspect-ratio letterboxing,
//! auto-resize on portrait/landscape rotation, and exact touch coordinate mapping.

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{Arc, Mutex};

    use crate::control_msg::{
        ControlMsg, KeyEventAction, MotionEventAction, POINTER_ID_MOUSE,
    };
    use crate::controller::ControllerHandle;
    use crate::coords::Position;

    type Hwnd = *mut c_void;
    type Hdc = *mut c_void;
    type Hinstance = *mut c_void;
    type Hbrush = *mut c_void;
    type Hcursor = *mut c_void;
    type Wparam = usize;
    type Lparam = isize;
    type Lresult = isize;
    type Bool = i32;
    type Dword = u32;
    type Atom = u16;

    const WS_OVERLAPPEDWINDOW: Dword = 0x00CF_0000;
    const WS_VISIBLE: Dword = 0x1000_0000;
    const CW_USEDEFAULT: i32 = -2147483648;
    const SW_SHOW: i32 = 5;
    const PM_REMOVE: u32 = 0x0001;
    const WM_DESTROY: u32 = 0x0002;
    const WM_SIZE: u32 = 0x0005;
    const WM_PAINT: u32 = 0x000F;
    const WM_CLOSE: u32 = 0x0010;
    const WM_QUIT: u32 = 0x0012;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_RBUTTONDOWN: u32 = 0x0204;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    pub const WM_APP_FRAME: u32 = 0x8001;
    const IDC_ARROW: *const u16 = 32512 as *const u16;
    const DIB_RGB_COLORS: u32 = 0;
    const SRCCOPY: Dword = 0x00CC_0020;
    const BI_RGB: Dword = 0;
    const COLORONCOLOR: i32 = 3;
    const HALFTONE: i32 = 4;
    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const BLACK_BRUSH: i32 = 4;

    const AMOTION_EVENT_BUTTON_PRIMARY: u32 = 1;

    #[repr(C)]
    struct PointW {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: Wparam,
        l_param: Lparam,
        time: Dword,
        pt: PointW,
    }

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: Hcursor,
        h_cursor: Hcursor,
        hbr_background: Hbrush,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: Hcursor,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: Dword,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: Dword,
        bi_size_image: Dword,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: Dword,
        bi_clr_important: Dword,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: Hdc,
        f_erase: Bool,
        rc_paint: Rect,
        f_restore: Bool,
        f_inc_update: Bool,
        rgb_reserved: [u8; 32],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetProcessDPIAware() -> Bool;
        fn LoadIconW(instance: Hinstance, icon_name: *const u16) -> Hcursor;
        fn RegisterClassExW(wc: *const WndClassExW) -> Atom;
        fn CreateWindowExW(
            ex_style: Dword,
            class_name: *const u16,
            window_name: *const u16,
            style: Dword,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: Hwnd,
            menu: Hwnd,
            instance: Hinstance,
            param: *mut c_void,
        ) -> Hwnd;
        fn ShowWindow(hwnd: Hwnd, cmd_show: i32) -> Bool;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, w_param: Wparam, l_param: Lparam) -> Lresult;
        fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> Bool;
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> Bool;
        fn PostMessageW(hwnd: Hwnd, msg: u32, w_param: Wparam, l_param: Lparam) -> Bool;
        fn TranslateMessage(msg: *const Msg) -> Bool;
        fn DispatchMessageW(msg: *const Msg) -> Lresult;
        fn PostQuitMessage(exit_code: i32);
        fn DestroyWindow(hwnd: Hwnd) -> Bool;
        fn LoadCursorW(instance: Hinstance, cursor_name: *const u16) -> Hcursor;
        fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> Bool;
        fn GetDC(hwnd: Hwnd) -> Hdc;
        fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
        fn BeginPaint(hwnd: Hwnd, ps: *mut PaintStruct) -> Hdc;
        fn EndPaint(hwnd: Hwnd, ps: *const PaintStruct) -> Bool;
        fn FillRect(hdc: Hdc, rect: *const Rect, hbr: Hbrush) -> i32;
        fn SetCapture(hwnd: Hwnd) -> Hwnd;
        fn ReleaseCapture() -> Bool;
        fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, new_long: isize) -> isize;
        fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
        fn AdjustWindowRect(rect: *mut Rect, style: Dword, menu: Bool) -> Bool;
        fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> Bool;
        fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> Bool;
        fn GetSystemMetrics(index: i32) -> i32;
        fn InvalidateRect(hwnd: Hwnd, rect: *const Rect, erase: Bool) -> Bool;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn GetStockObject(index: i32) -> Hbrush;
        fn SetStretchBltMode(hdc: Hdc, mode: i32) -> i32;
        fn SetBrushOrgEx(hdc: Hdc, x: i32, y: i32, prev: *mut PointW) -> Bool;
        fn StretchDIBits(
            hdc: Hdc,
            x_dest: i32,
            y_dest: i32,
            dest_width: i32,
            dest_height: i32,
            x_src: i32,
            y_src: i32,
            src_width: i32,
            src_height: i32,
            bits: *const c_void,
            lpbmi: *const BitmapInfo,
            i_usage: u32,
            rop: Dword,
        ) -> i32;
    }

    const GWLP_USERDATA: i32 = -21;

    pub struct SharedFrame {
        pub width: u32,
        pub height: u32,
        /// Top-down BGRA32 pixel buffer.
        pub bgra: Vec<u8>,
        pub dirty: bool,
    }

    struct WindowState {
        controller: Option<ControllerHandle>,
        frame: Arc<Mutex<SharedFrame>>,
        device_w: u16,
        device_h: u16,
        last_aspect_w: u32,
        last_aspect_h: u32,
        bars_dirty: bool,
        mouse_down: bool,
        closed: bool,
    }

    /// Compute aspect-ratio-preserving destination rect inside client area `(cw, ch)`.
    fn letterbox_rect(cw: i32, ch: i32, fw: u32, fh: u32) -> (i32, i32, i32, i32) {
        if fw == 0 || fh == 0 || cw <= 0 || ch <= 0 {
            return (0, 0, cw.max(1), ch.max(1));
        }
        let scale_x = cw as f64 / fw as f64;
        let scale_y = ch as f64 / fh as f64;
        let scale = scale_x.min(scale_y);
        let dw = (fw as f64 * scale).round().max(1.0) as i32;
        let dh = (fh as f64 * scale).round().max(1.0) as i32;
        let ox = (cw - dw) / 2;
        let oy = (ch - dh) / 2;
        (ox, oy, dw, dh)
    }

    /// Compute a comfortable initial/rotated window client size fitting the monitor.
    fn fit_window_size(fw: u32, fh: u32) -> (i32, i32) {
        if fw == 0 || fh == 0 {
            return (420, 900);
        }
        let (scr_w, scr_h) = unsafe {
            (
                GetSystemMetrics(SM_CXSCREEN).max(800),
                GetSystemMetrics(SM_CYSCREEN).max(600),
            )
        };
        let max_w = (scr_w as f64 * 0.85) as i32;
        let max_h = (scr_h as f64 * 0.85) as i32;
        let (_, _, dw, dh) = letterbox_rect(max_w, max_h, fw, fh);
        (dw.max(240), dh.max(240))
    }

    impl WindowState {
        fn map_pos(&self, hwnd: Hwnd, l_param: Lparam) -> Option<Position> {
            let x = (l_param & 0xFFFF) as i16 as i32;
            let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
            let mut rect = Rect {
                left: 0,
                top: 0,
                right: 1,
                bottom: 1,
            };
            unsafe {
                GetClientRect(hwnd, &mut rect);
            }
            let cw = (rect.right - rect.left).max(1);
            let ch = (rect.bottom - rect.top).max(1);
            let (ox, oy, dw_rect, dh_rect) =
                letterbox_rect(cw, ch, self.device_w as u32, self.device_h as u32);
            let rel_x = (x - ox).clamp(0, dw_rect - 1) as f32;
            let rel_y = (y - oy).clamp(0, dh_rect - 1) as f32;
            let dw = self.device_w.max(1);
            let dh = self.device_h.max(1);
            let dx = ((rel_x / dw_rect as f32) * dw as f32).clamp(0.0, (dw - 1) as f32) as i32;
            let dy = ((rel_y / dh_rect as f32) * dh as f32).clamp(0.0, (dh - 1) as f32) as i32;
            Some(Position::new(dx, dy, dw, dh))
        }

        fn send(&self, msg: ControlMsg) {
            if let Some(ref ctrl) = self.controller {
                let _ = ctrl.push(msg);
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        w_param: Wparam,
        l_param: Lparam,
    ) -> Lresult {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, w_param, l_param);
        }
        let state = &mut *ptr;

        match msg {
            WM_CLOSE => {
                state.closed = true;
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                state.closed = true;
                PostQuitMessage(0);
                0
            }
            WM_ERASEBKGND => 1,
            WM_SIZE => {
                state.bars_dirty = true;
                InvalidateRect(hwnd, ptr::null(), 0);
                0
            }
            WM_APP_FRAME => {
                let frame_info = state
                    .frame
                    .lock()
                    .ok()
                    .filter(|f| f.dirty)
                    .map(|f| (f.width, f.height));
                if let Some((fw, fh)) = frame_info {
                    if fw != state.last_aspect_w || fh != state.last_aspect_h {
                        state.last_aspect_w = fw;
                        state.last_aspect_h = fh;
                        state.device_w = fw as u16;
                        state.device_h = fh as u16;
                        state.bars_dirty = true;
                        let (cw, ch) = fit_window_size(fw, fh);
                        let mut rect = Rect {
                            left: 0,
                            top: 0,
                            right: cw,
                            bottom: ch,
                        };
                        AdjustWindowRect(&mut rect, WS_OVERLAPPEDWINDOW, 0);
                        SetWindowPos(
                            hwnd,
                            ptr::null_mut(),
                            0,
                            0,
                            rect.right - rect.left,
                            rect.bottom - rect.top,
                            SWP_NOMOVE | SWP_NOZORDER,
                        );
                    }
                    let hdc = GetDC(hwnd);
                    if !hdc.is_null() {
                        blit_frame(hwnd, hdc, &state.frame, state.bars_dirty);
                        state.bars_dirty = false;
                        ReleaseDC(hwnd, hdc);
                    }
                }
                0
            }
            WM_PAINT => {
                let mut ps = std::mem::zeroed::<PaintStruct>();
                let hdc = BeginPaint(hwnd, &mut ps);
                blit_frame(hwnd, hdc, &state.frame, true);
                state.bars_dirty = false;
                EndPaint(hwnd, &ps);
                0
            }
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                state.mouse_down = true;
                if let Some(position) = state.map_pos(hwnd, l_param) {
                    state.send(ControlMsg::InjectTouchEvent {
                        action: MotionEventAction::Down,
                        pointer_id: POINTER_ID_MOUSE,
                        position,
                        pressure: 1.0,
                        action_button: AMOTION_EVENT_BUTTON_PRIMARY,
                        buttons: AMOTION_EVENT_BUTTON_PRIMARY,
                    });
                }
                0
            }
            WM_MOUSEMOVE => {
                if state.mouse_down {
                    if let Some(position) = state.map_pos(hwnd, l_param) {
                        state.send(ControlMsg::InjectTouchEvent {
                            action: MotionEventAction::Move,
                            pointer_id: POINTER_ID_MOUSE,
                            position,
                            pressure: 1.0,
                            action_button: 0,
                            buttons: AMOTION_EVENT_BUTTON_PRIMARY,
                        });
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                state.mouse_down = false;
                if let Some(position) = state.map_pos(hwnd, l_param) {
                    state.send(ControlMsg::InjectTouchEvent {
                        action: MotionEventAction::Up,
                        pointer_id: POINTER_ID_MOUSE,
                        position,
                        pressure: 0.0,
                        action_button: AMOTION_EVENT_BUTTON_PRIMARY,
                        buttons: 0,
                    });
                }
                0
            }
            WM_RBUTTONDOWN => {
                state.send(ControlMsg::BackOrScreenOn {
                    action: KeyEventAction::Down,
                });
                0
            }
            WM_RBUTTONUP => {
                state.send(ControlMsg::BackOrScreenOn {
                    action: KeyEventAction::Up,
                });
                0
            }
            WM_MOUSEWHEEL => {
                let delta = ((w_param >> 16) & 0xFFFF) as i16 as f32 / 120.0;
                if let Some(position) = state.map_pos(hwnd, l_param) {
                    state.send(ControlMsg::InjectScrollEvent {
                        position,
                        hscroll: 0.0,
                        vscroll: delta,
                        buttons: 0,
                    });
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }

    fn blit_frame(hwnd: Hwnd, hdc: Hdc, shared: &Arc<Mutex<SharedFrame>>, clear_bars: bool) {
        let Ok(mut frame) = shared.lock() else {
            return;
        };
        if frame.width == 0 || frame.height == 0 || frame.bgra.is_empty() {
            return;
        }
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 1,
            bottom: 1,
        };
        unsafe {
            GetClientRect(hwnd, &mut rect);
            let cw = (rect.right - rect.left).max(1);
            let ch = (rect.bottom - rect.top).max(1);
            let (ox, oy, dw, dh) = letterbox_rect(cw, ch, frame.width, frame.height);

            if clear_bars && (ox > 0 || oy > 0) {
                let black = GetStockObject(BLACK_BRUSH);
                if ox > 0 {
                    let left_bar = Rect { left: 0, top: 0, right: ox, bottom: ch };
                    let right_bar = Rect { left: ox + dw, top: 0, right: cw, bottom: ch };
                    FillRect(hdc, &left_bar, black);
                    FillRect(hdc, &right_bar, black);
                }
                if oy > 0 {
                    let top_bar = Rect { left: 0, top: 0, right: cw, bottom: oy };
                    let bot_bar = Rect { left: 0, top: oy + dh, right: cw, bottom: ch };
                    FillRect(hdc, &top_bar, black);
                    FillRect(hdc, &bot_bar, black);
                }
            }

            let bmi = BitmapInfo {
                bmi_header: BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as Dword,
                    bi_width: frame.width as i32,
                    // Negative height = top-down DIB
                    bi_height: -(frame.height as i32),
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: BI_RGB,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            // Fast COLORONCOLOR blit when near 1:1 (saves ~15-30ms CPU/frame vs HALFTONE);
            // only use HALFTONE when downscaling heavily.
            let heavy_downscale = (frame.width as f32 > dw as f32 * 1.45)
                || (frame.height as f32 > dh as f32 * 1.45);
            if heavy_downscale {
                SetStretchBltMode(hdc, HALFTONE);
                SetBrushOrgEx(hdc, 0, 0, ptr::null_mut());
            } else {
                SetStretchBltMode(hdc, COLORONCOLOR);
            }
            StretchDIBits(
                hdc,
                ox,
                oy,
                dw,
                dh,
                0,
                0,
                frame.width as i32,
                frame.height as i32,
                frame.bgra.as_ptr() as *const c_void,
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
        frame.dirty = false;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub struct NativeWindow {
        hwnd: Hwnd,
        state: Box<WindowState>,
    }

    impl NativeWindow {
        pub fn open(
            title: &str,
            init_w: i32,
            init_h: i32,
            controller: Option<ControllerHandle>,
            frame: Arc<Mutex<SharedFrame>>,
        ) -> Option<Self> {
            unsafe {
                // Prevent Windows DWM scaling blur on 125%/150% laptop displays.
                SetProcessDPIAware();

                let h_instance = GetModuleHandleW(ptr::null());
                let class_name = to_wide("PhoneMirrorNativeWindow");
                let h_icon = LoadIconW(h_instance, 1usize as *const u16);
                let wc = WndClassExW {
                    cb_size: std::mem::size_of::<WndClassExW>() as u32,
                    style: 0,
                    lpfn_wnd_proc: Some(wnd_proc),
                    cb_cls_extra: 0,
                    cb_wnd_extra: 0,
                    h_instance,
                    h_icon,
                    h_cursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                    hbr_background: GetStockObject(BLACK_BRUSH),
                    lpsz_menu_name: ptr::null(),
                    lpsz_class_name: class_name.as_ptr(),
                    h_icon_sm: h_icon,
                };
                RegisterClassExW(&wc);

                let (client_w, client_h) = fit_window_size(init_w.max(1) as u32, init_h.max(1) as u32);
                let mut rect = Rect {
                    left: 0,
                    top: 0,
                    right: client_w,
                    bottom: client_h,
                };
                AdjustWindowRect(&mut rect, WS_OVERLAPPEDWINDOW, 0);

                let win_title = to_wide(title);
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    win_title.as_ptr(),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    h_instance,
                    ptr::null_mut(),
                );
                if hwnd.is_null() {
                    return None;
                }

                let mut state = Box::new(WindowState {
                    controller,
                    frame,
                    device_w: init_w.max(1) as u16,
                    device_h: init_h.max(1) as u16,
                    last_aspect_w: 0,
                    last_aspect_h: 0,
                    bars_dirty: true,
                    mouse_down: false,
                    closed: false,
                });
                let state_ptr: *mut WindowState = &mut *state;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
                ShowWindow(hwnd, SW_SHOW);

                Some(Self { hwnd, state })
            }
        }

        /// Thread-safe handle to wake the window immediately when a frame is decoded.
        pub fn hwnd_raw(&self) -> usize {
            self.hwnd as usize
        }

        pub fn notify_frame(hwnd_raw: usize) {
            if hwnd_raw != 0 {
                unsafe {
                    PostMessageW(hwnd_raw as Hwnd, WM_APP_FRAME, 0, 0);
                }
            }
        }

        /// Blocking event loop: 0% CPU when idle, sub-ms wake on each decoded frame.
        pub fn run_event_loop(&mut self) {
            unsafe {
                let mut msg = std::mem::zeroed::<Msg>();
                while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    if self.state.closed {
                        break;
                    }
                }
            }
        }

        pub fn set_device_size(&mut self, w: u16, h: u16) {
            self.state.device_w = w.max(1);
            self.state.device_h = h.max(1);
        }

        pub fn set_title(&self, title: &str) {
            let wide = to_wide(title);
            unsafe {
                SetWindowTextW(self.hwnd, wide.as_ptr());
            }
        }

        /// Process pending Win32 events (kept for compatibility).
        pub fn pump_and_present(&mut self) -> Option<bool> {
            unsafe {
                let mut msg = std::mem::zeroed::<Msg>();
                while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if msg.message == WM_QUIT {
                        return None;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if self.state.closed {
                    return None;
                }
            }
            Some(false)
        }
    }

    impl Drop for NativeWindow {
        fn drop(&mut self) {
            unsafe {
                if !self.state.closed {
                    SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                    DestroyWindow(self.hwnd);
                }
            }
        }
    }
}

#[cfg(windows)]
pub use win::{NativeWindow, SharedFrame};

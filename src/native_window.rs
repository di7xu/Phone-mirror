//! Native Win32 display window & direct mouse/touch/scroll input.
//! Zero SDL3, zero external crates — calls `user32.dll` / `gdi32.dll` / `kernel32.dll` directly.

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
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_RBUTTONDOWN: u32 = 0x0204;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const IDC_ARROW: *const u16 = 32512 as *const u16;
    const DIB_RGB_COLORS: u32 = 0;
    const SRCCOPY: Dword = 0x00CC_0020;
    const BI_RGB: Dword = 0;
    const COLORONCOLOR: i32 = 3;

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
        fn SetCapture(hwnd: Hwnd) -> Hwnd;
        fn ReleaseCapture() -> Bool;
        fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, new_long: isize) -> isize;
        fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
        fn AdjustWindowRect(rect: *mut Rect, style: Dword, menu: Bool) -> Bool;
        fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> Bool;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn SetStretchBltMode(hdc: Hdc, mode: i32) -> i32;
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
        mouse_down: bool,
        closed: bool,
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
            let cw = (rect.right - rect.left).max(1) as f32;
            let ch = (rect.bottom - rect.top).max(1) as f32;
            let dw = self.device_w.max(1);
            let dh = self.device_h.max(1);
            let dx = ((x as f32 / cw) * dw as f32).clamp(0.0, (dw - 1) as f32) as i32;
            let dy = ((y as f32 / ch) * dh as f32).clamp(0.0, (dh - 1) as f32) as i32;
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
            WM_SIZE => 0,
            WM_PAINT => {
                let mut ps = std::mem::zeroed::<PaintStruct>();
                let hdc = BeginPaint(hwnd, &mut ps);
                blit_frame(hwnd, hdc, &state.frame);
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

    fn blit_frame(hwnd: Hwnd, hdc: Hdc, shared: &Arc<Mutex<SharedFrame>>) {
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
            let dw = (rect.right - rect.left).max(1);
            let dh = (rect.bottom - rect.top).max(1);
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
            SetStretchBltMode(hdc, COLORONCOLOR);
            StretchDIBits(
                hdc,
                0,
                0,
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
                    hbr_background: ptr::null_mut(),
                    lpsz_menu_name: ptr::null(),
                    lpsz_class_name: class_name.as_ptr(),
                    h_icon_sm: h_icon,
                };
                RegisterClassExW(&wc);

                let mut rect = Rect {
                    left: 0,
                    top: 0,
                    right: init_w.max(240),
                    bottom: init_h.max(400),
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
                    mouse_down: false,
                    closed: false,
                });
                let state_ptr: *mut WindowState = &mut *state;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
                ShowWindow(hwnd, SW_SHOW);

                Some(Self { hwnd, state })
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

        /// Process pending Win32 events and present the latest decoded frame.
        /// Returns `false` once the user closes the window.
        pub fn pump_and_present(&mut self) -> bool {
            unsafe {
                let mut msg = std::mem::zeroed::<Msg>();
                while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if msg.message == WM_QUIT {
                        return false;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if self.state.closed {
                    return false;
                }
                let is_dirty = self.state.frame.lock().map(|f| f.dirty).unwrap_or(false);
                if is_dirty {
                    let hdc = GetDC(self.hwnd);
                    if !hdc.is_null() {
                        blit_frame(self.hwnd, hdc, &self.state.frame);
                        ReleaseDC(self.hwnd, hdc);
                    }
                }
            }
            true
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

//! Windows 系统托盘。
//!
//! 应用启动后在通知区域放置托盘图标：
//! - 左键单击 / 双击：显示并激活主窗口（最小化时恢复）；
//! - 右键：弹出菜单，显示 / 隐藏主窗口或退出应用；
//! - 关闭主窗口：隐藏到托盘，应用继续在后台运行；
//! - 其他平台：空操作，不拦截窗口关闭。

use gpui_kit::{App, Window};

/// 安装系统托盘，并接管主窗口的关闭请求。
///
/// 返回 `true` 表示托盘已就绪，之后关闭主窗口会隐藏到托盘；安装失败时返回
/// `false`，主窗口保持原来的关闭行为。
pub fn install(window: &mut Window, cx: &mut App) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::install(window, cx)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, cx);
        false
    }
}

/// 显示并激活主窗口；最小化时先恢复。
pub fn show(window: &Window) {
    #[cfg(target_os = "windows")]
    windows_impl::show(window);

    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

/// 把主窗口隐藏到托盘。
pub fn hide(window: &Window) {
    #[cfg(target_os = "windows")]
    windows_impl::hide(window);

    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

/// 移除托盘图标并销毁托盘消息窗口。应在应用退出时调用。
pub fn shutdown() {
    #[cfg(target_os = "windows")]
    windows_impl::shutdown();
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Mutex, OnceLock};

    use futures::StreamExt;
    use futures::channel::mpsc::{UnboundedSender, unbounded};
    use gpui_kit::{App, Window};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION,
        NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        GetCursorPos, HICON, IDI_APPLICATION, IMAGE_ICON, IsIconic, IsWindowVisible,
        LR_DEFAULTSIZE, LR_SHARED, LoadIconW, LoadImageW, MF_SEPARATOR, MF_STRING, PostMessageW,
        RegisterClassExW, RegisterWindowMessageW, SW_HIDE, SW_RESTORE, SW_SHOW,
        SetForegroundWindow, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY,
        TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, UnregisterClassW, WINDOW_EX_STYLE,
        WINDOW_STYLE, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
        WNDCLASSEXW,
    };
    use windows::core::{PCWSTR, w};

    use crate::APP_TITLE;

    /// 托盘图标的标识；一个隐藏窗口可以承载多个图标，这里只用一个。
    const TRAY_ICON_ID: u32 = 1;
    /// 托盘图标回调消息（`WM_APP + 1`）。
    const TRAY_CALLBACK_MESSAGE: u32 = 0x8001;
    /// `windows` crate 尚未生成 `NIN_KEYSELECT` 常量。
    const NIN_KEYSELECT: u32 = 0x0401;
    const MENU_SHOW: u32 = 1001;
    const MENU_HIDE: u32 = 1002;
    const MENU_EXIT: u32 = 1003;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TrayCommand {
        Show,
        Hide,
        Exit,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TrayEvent {
        Show,
        ContextMenu,
        Other,
    }

    struct TrayState {
        hwnd: HWND,
        icon: HICON,
        main_hwnd: HWND,
        hinstance: HINSTANCE,
        class_name: Vec<u16>,
    }

    impl Drop for TrayState {
        fn drop(&mut self) {
            unsafe {
                let data = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: TRAY_ICON_ID,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                let _ = DestroyWindow(self.hwnd);
                let _ = UnregisterClassW(PCWSTR(self.class_name.as_ptr()), Some(self.hinstance));
            }
        }
    }

    static QUITTING: AtomicBool = AtomicBool::new(false);
    static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

    thread_local! {
        static TRAY: RefCell<Option<TrayState>> = const { RefCell::new(None) };
    }

    fn command_sender() -> &'static Mutex<Option<UnboundedSender<TrayCommand>>> {
        static SENDER: OnceLock<Mutex<Option<UnboundedSender<TrayCommand>>>> = OnceLock::new();
        SENDER.get_or_init(|| Mutex::new(None))
    }

    pub(super) fn install(window: &mut Window, cx: &mut App) -> bool {
        if TRAY.with(|cell| cell.borrow().is_some()) {
            return true;
        }
        let Some(main_hwnd) = hwnd_of(window) else {
            return false;
        };
        let Ok(module) = (unsafe { GetModuleHandleW(None) }) else {
            return false;
        };
        let hinstance = HINSTANCE(module.0);

        // 用进程号区分消息窗口类名，避免同一进程内重复注册或与其他实例冲突。
        let class_name = wide(&format!("NgyWorkspaceTrayWindow-{}", std::process::id()));
        let window_title = wide(APP_TITLE);
        let window_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&window_class) } == 0 {
            return false;
        }

        // 创建从不显示的顶层窗口承载托盘回调；比 HWND_MESSAGE 更适合作为
        // TrackPopupMenuEx 的宿主，右键菜单可以正常获得焦点并自动关闭。
        let tray_hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(window_title.as_ptr()),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance),
                None,
            )
        };
        let Ok(tray_hwnd) = tray_hwnd else {
            unsafe {
                let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), Some(hinstance));
            }
            return false;
        };

        let Some(icon) = load_tray_icon(hinstance) else {
            cleanup_failed_window(tray_hwnd, hinstance, &class_name);
            return false;
        };
        if !add_icon(tray_hwnd, icon) {
            cleanup_failed_window(tray_hwnd, hinstance, &class_name);
            return false;
        }

        let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        TASKBAR_CREATED.store(taskbar_created, Ordering::SeqCst);
        TRAY.with(|cell| {
            *cell.borrow_mut() = Some(TrayState {
                hwnd: tray_hwnd,
                icon,
                main_hwnd,
                hinstance,
                class_name,
            });
        });

        let (sender, mut receiver) = unbounded::<TrayCommand>();
        if let Ok(mut guard) = command_sender().lock() {
            *guard = Some(sender);
        }

        let window_handle: gpui_kit::AnyWindowHandle = gpui_kit::Window::window_handle(window);
        cx.spawn(async move |cx| {
            while let Some(command) = receiver.next().await {
                match command {
                    TrayCommand::Show => {
                        let _ = window_handle.update(cx, |_, window, _| show(window));
                    }
                    TrayCommand::Hide => {
                        let _ = window_handle.update(cx, |_, window, _| hide(window));
                    }
                    TrayCommand::Exit => {
                        QUITTING.store(true, Ordering::SeqCst);
                        cx.update(|cx| cx.quit());
                        break;
                    }
                }
            }
        })
        .detach();

        // 只有托盘安装成功后才拦截关闭，否则用户会无法正常退出应用。
        window.on_window_should_close(cx, |window, _| {
            if QUITTING.load(Ordering::SeqCst) {
                return true;
            }
            hide(window);
            false
        });
        true
    }

    pub(super) fn show(window: &Window) {
        if let Some(hwnd) = hwnd_of(window) {
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                }
            }
        }
        window.activate_window();
    }

    pub(super) fn hide(window: &Window) {
        if let Some(hwnd) = hwnd_of(window) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    pub(super) fn shutdown() {
        if let Ok(mut guard) = command_sender().lock() {
            guard.take();
        }
        TASKBAR_CREATED.store(0, Ordering::SeqCst);
        TRAY.with(|cell| {
            cell.borrow_mut().take();
        });
    }

    fn cleanup_failed_window(hwnd: HWND, hinstance: HINSTANCE, class_name: &[u16]) {
        unsafe {
            let _ = DestroyWindow(hwnd);
            let _ = UnregisterClassW(PCWSTR(class_name.as_ptr()), Some(hinstance));
        }
    }

    fn hwnd_of(window: &Window) -> Option<HWND> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return None;
        };
        Some(HWND(win32.hwnd.get() as *mut c_void))
    }

    fn load_tray_icon(hinstance: HINSTANCE) -> Option<HICON> {
        unsafe {
            if let Ok(handle) = LoadImageW(
                Some(hinstance),
                PCWSTR(1 as _),
                IMAGE_ICON,
                0,
                0,
                LR_DEFAULTSIZE | LR_SHARED,
            ) {
                let icon = HICON(handle.0);
                if !icon.0.is_null() {
                    return Some(icon);
                }
            }
            LoadIconW(None, IDI_APPLICATION)
                .ok()
                .filter(|icon| !icon.0.is_null())
        }
    }

    fn notify_icon_data(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: TRAY_CALLBACK_MESSAGE,
            hIcon: icon,
            ..Default::default()
        };
        copy_wide(&mut data.szTip, APP_TITLE);
        data
    }

    fn add_icon(hwnd: HWND, icon: HICON) -> bool {
        let mut data = notify_icon_data(hwnd, icon);
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                return false;
            }
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
        true
    }

    /// Explorer 重启后会广播 `TaskbarCreated`，此时需要重新注册托盘图标。
    fn re_add_icon(hwnd: HWND) {
        let icon = TRAY.with(|cell| {
            cell.borrow()
                .as_ref()
                .filter(|state| state.hwnd == hwnd)
                .map(|state| state.icon)
        });
        if let Some(icon) = icon {
            let _ = add_icon(hwnd, icon);
        }
    }

    fn send_command(command: TrayCommand) {
        let Ok(guard) = command_sender().lock() else {
            return;
        };
        if let Some(sender) = guard.as_ref() {
            let _ = sender.unbounded_send(command);
        }
    }

    fn is_window_shown(hwnd: HWND) -> bool {
        unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() }
    }

    fn toggle_menu_item(main_visible: bool) -> (&'static str, TrayCommand) {
        if main_visible {
            ("隐藏到托盘", TrayCommand::Hide)
        } else {
            ("显示主窗口", TrayCommand::Show)
        }
    }

    fn show_context_menu(hwnd: HWND) {
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
        let main_visible = TRAY.with(|cell| {
            cell.borrow()
                .as_ref()
                .is_some_and(|state| is_window_shown(state.main_hwnd))
        });
        let (toggle_label, toggle_command) = toggle_menu_item(main_visible);
        let toggle_label = wide(toggle_label);
        let exit_label = wide("退出");
        let toggle_id = match toggle_command {
            TrayCommand::Show => MENU_SHOW,
            TrayCommand::Hide => MENU_HIDE,
            TrayCommand::Exit => MENU_EXIT,
        };

        unsafe {
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                toggle_id as usize,
                PCWSTR(toggle_label.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                MENU_EXIT as usize,
                PCWSTR(exit_label.as_ptr()),
            );
        }

        let mut point = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut point);
            let _ = SetForegroundWindow(hwnd);
        }
        let flags =
            TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY;
        let selected = unsafe { TrackPopupMenuEx(menu, flags.0, point.x, point.y, hwnd, None) };
        unsafe {
            let _ = DestroyMenu(menu);
            // 菜单关闭后补一条空消息，避免点击菜单外部时残留菜单循环。
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        }

        match selected.0 as u32 {
            MENU_SHOW => send_command(TrayCommand::Show),
            MENU_HIDE => send_command(TrayCommand::Hide),
            MENU_EXIT => send_command(TrayCommand::Exit),
            _ => {}
        }
    }

    /// 解析托盘回调参数，兼容 `NOTIFYICON_VERSION_4` 和旧版布局。
    fn decode_tray_callback(lparam: isize, wparam: usize) -> (u32, u32) {
        let raw = lparam as usize as u32;
        let event = raw & 0xFFFF;
        let icon_id = raw >> 16;
        // 旧版回调：wParam 是图标 ID，lParam 是鼠标消息本身。
        if raw <= 0xFFFF && wparam as u32 == TRAY_ICON_ID {
            (event, TRAY_ICON_ID)
        } else {
            (event, icon_id)
        }
    }

    fn tray_event(event: u32) -> TrayEvent {
        match event {
            NIN_SELECT | NIN_KEYSELECT | WM_LBUTTONUP | WM_LBUTTONDBLCLK => TrayEvent::Show,
            WM_CONTEXTMENU | WM_RBUTTONUP => TrayEvent::ContextMenu,
            _ => TrayEvent::Other,
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            let taskbar_created = TASKBAR_CREATED.load(Ordering::SeqCst);
            if taskbar_created != 0 && msg == taskbar_created {
                re_add_icon(hwnd);
                return LRESULT(0);
            }
            if msg == TRAY_CALLBACK_MESSAGE {
                let (event, icon_id) = decode_tray_callback(lparam.0, wparam.0);
                if icon_id == TRAY_ICON_ID {
                    match tray_event(event) {
                        TrayEvent::Show => send_command(TrayCommand::Show),
                        TrayEvent::ContextMenu => show_context_menu(hwnd),
                        TrayEvent::Other => {}
                    }
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn copy_wide(dst: &mut [u16], text: &str) {
        let mut units = text.encode_utf16();
        for slot in dst.iter_mut() {
            let unit = units.next().unwrap_or(0);
            *slot = unit;
            if unit == 0 {
                break;
            }
        }
        if let Some(last) = dst.last_mut() {
            *last = 0;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn decodes_version4_callback_layout() {
            let lparam = ((TRAY_ICON_ID as usize) << 16) | (NIN_SELECT as usize);
            assert_eq!(
                decode_tray_callback(lparam as isize, 0),
                (NIN_SELECT, TRAY_ICON_ID)
            );
            assert_eq!(tray_event(NIN_SELECT), TrayEvent::Show);
        }

        #[test]
        fn decodes_classic_callback_layout() {
            let lparam = WM_LBUTTONUP as usize;
            assert_eq!(
                decode_tray_callback(lparam as isize, TRAY_ICON_ID as usize),
                (WM_LBUTTONUP, TRAY_ICON_ID)
            );
            assert_eq!(tray_event(WM_RBUTTONUP), TrayEvent::ContextMenu);
        }

        #[test]
        fn ignores_other_tray_icons() {
            let lparam = (((TRAY_ICON_ID + 1) as usize) << 16) | (NIN_SELECT as usize);
            let (event, icon_id) = decode_tray_callback(lparam as isize, 0);
            assert_eq!(event, NIN_SELECT);
            assert_ne!(icon_id, TRAY_ICON_ID);
        }

        #[test]
        fn toggle_menu_item_reflects_window_state() {
            assert_eq!(toggle_menu_item(false), ("显示主窗口", TrayCommand::Show));
            assert_eq!(toggle_menu_item(true), ("隐藏到托盘", TrayCommand::Hide));
        }

        #[test]
        fn tooltip_is_truncated_and_null_terminated() {
            let mut buffer = [1u16; 4];
            copy_wide(&mut buffer, "abcd");
            assert_eq!(
                buffer,
                [u16::from(b'a'), u16::from(b'b'), u16::from(b'c'), 0]
            );
        }
    }
}

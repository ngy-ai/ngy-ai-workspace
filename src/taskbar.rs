//! Windows 任务栏角标与悬停提示。
//!
//! 主窗口在任务栏上的按钮通过 `ITaskbarList3` 显示当日有消息的对象数：
//! 角标是红底白字的数字（超过 99 显示 `99+`，为 0 时清空），悬停提示显示
//! `@` 群数与单聊人数的分项。其他平台为空操作。

use gpui_kit::Window;

use crate::dingtalk::DailyObjectCounts;

/// 更新任务栏角标和悬停提示。
pub fn update(window: &Window, counts: &DailyObjectCounts) {
    #[cfg(target_os = "windows")]
    windows_impl::update(window, counts);

    #[cfg(not(target_os = "windows"))]
    let _ = (window, counts);
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{COLORREF, HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
        CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET,
        DEFAULT_PITCH, DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CENTER, DT_NOCLIP, DT_SINGLELINE,
        DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FF_DONTCARE, FW_BOLD, HBITMAP,
        OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    };
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::ITaskbarList3;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, DestroyIcon, HICON, ICONINFO,
    };
    use windows::core::{BOOL, PCWSTR, w};

    use gpui_kit::Window;

    use crate::dingtalk::DailyObjectCounts;

    /// 角标边长（像素）。32×32 在 100%–200% 缩放下都清晰。
    const ICON_SIZE: i32 = 32;
    /// 角标红色底（亮色 / 暗色任务栏上都醒目）。
    const BADGE_RGB: (f32, f32, f32) = (240.0, 68.0, 56.0);
    /// `CLSID_TaskbarList`（windows crate 未生成该常量）。
    const CLSID_TASKBAR_LIST: windows::core::GUID =
        windows::core::GUID::from_u128(0x56fdf344_fd6d_11d0_958a_006097c9a090);

    thread_local! {
        static TASKBAR: RefCell<Option<ITaskbarList3>> = const { RefCell::new(None) };
        static CURRENT_ICON: RefCell<Option<HICON>> = const { RefCell::new(None) };
    }

    pub fn update(window: &Window, counts: &DailyObjectCounts) {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return;
        };
        let hwnd = HWND(win32.hwnd.get() as *mut c_void);
        let Some(taskbar) = taskbar() else {
            return;
        };

        let tooltip = wide(&counts.summary());
        unsafe {
            let _ = taskbar.SetThumbnailTooltip(hwnd, PCWSTR(tooltip.as_ptr()));
        }

        let label = counts.badge_label();
        let icon = label
            .as_deref()
            .and_then(create_badge_icon)
            .unwrap_or(HICON(ptr::null_mut()));
        let description = match label {
            Some(label) => format!("今日有消息的对象数：{label}"),
            None => "今日暂无 @ 或单聊消息".to_string(),
        };
        let description = wide(&description);
        unsafe {
            let _ = taskbar.SetOverlayIcon(hwnd, icon, PCWSTR(description.as_ptr()));
        }
        // 旧图标在设置新图标之后再释放，避免任务栏仍在使用时失效。
        CURRENT_ICON.with(|cell| {
            if let Some(old) = cell.borrow_mut().replace(icon) {
                unsafe {
                    let _ = DestroyIcon(old);
                }
            }
        });
    }

    fn taskbar() -> Option<ITaskbarList3> {
        TASKBAR.with(|cell| {
            let mut slot = cell.borrow_mut();
            if slot.is_none() {
                let created: windows::core::Result<ITaskbarList3> =
                    unsafe { CoCreateInstance(&CLSID_TASKBAR_LIST, None, CLSCTX_INPROC_SERVER) };
                if let Ok(list) = created
                    && unsafe { list.HrInit() }.is_ok()
                {
                    *slot = Some(list);
                }
            }
            slot.clone()
        })
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 画一个 32×32 的圆形数字角标：红底白字，圆外透明。
    fn create_badge_icon(label: &str) -> Option<HICON> {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ICON_SIZE,
                biHeight: -ICON_SIZE, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        unsafe {
            let mut color_bits: *mut c_void = ptr::null_mut();
            let color =
                CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut color_bits, None, 0).ok()?;
            let mut mask_bits: *mut c_void = ptr::null_mut();
            let Ok(mask) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut mask_bits, None, 0)
            else {
                let _ = DeleteObject(color.into());
                return None;
            };

            let pixel_count = (ICON_SIZE * ICON_SIZE) as usize;
            let color_pixels =
                std::slice::from_raw_parts_mut(color_bits.cast::<u32>(), pixel_count);
            let mask_pixels = std::slice::from_raw_parts_mut(mask_bits.cast::<u32>(), pixel_count);
            draw_circle(color_pixels);
            draw_label(mask, label);
            blend_label(color_pixels, mask_pixels);

            // CreateIconIndirect 不接受空 hbmMask；32bpp 图标由 alpha 决定透明，
            // 单色 mask 仍按圆形给出，兼容只读 mask 的旧路径。
            let monochrome_mask = create_monochrome_mask();
            if monochrome_mask.0.is_null() {
                let _ = DeleteObject(color.into());
                let _ = DeleteObject(mask.into());
                return None;
            }
            let icon_info = ICONINFO {
                fIcon: BOOL(1),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: monochrome_mask,
                hbmColor: color,
            };
            let icon = CreateIconIndirect(&icon_info).ok();

            let _ = DeleteObject(monochrome_mask.into());
            let _ = DeleteObject(color.into());
            let _ = DeleteObject(mask.into());
            icon
        }
    }

    /// 1bpp 单色 mask：圆外为 1（透明），圆内为 0（不透明），每行 32 位对齐。
    fn create_monochrome_mask() -> HBITMAP {
        let stride = ((ICON_SIZE + 31) / 32 * 4) as usize;
        let mut bytes = vec![0u8; stride * ICON_SIZE as usize];
        let center = (ICON_SIZE as f32 - 1.0) / 2.0;
        let radius = ICON_SIZE as f32 / 2.0 - 0.5;
        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let dx = x as f32 - center;
                let dy = y as f32 - center;
                let inside = (dx * dx + dy * dy).sqrt() <= radius + 0.5;
                if !inside {
                    let index = y as usize * stride + (x / 8) as usize;
                    bytes[index] |= 0x80 >> (x % 8);
                }
            }
        }
        unsafe {
            CreateBitmap(
                ICON_SIZE,
                ICON_SIZE,
                1,
                1,
                Some(bytes.as_ptr().cast::<c_void>()),
            )
        }
    }

    /// 在像素缓冲里画抗锯齿的圆形红底（预乘 alpha 的 BGRA）。
    fn draw_circle(pixels: &mut [u32]) {
        let center = (ICON_SIZE as f32 - 1.0) / 2.0;
        let radius = ICON_SIZE as f32 / 2.0 - 0.5;
        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let dx = x as f32 - center;
                let dy = y as f32 - center;
                let coverage = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                let index = (y * ICON_SIZE + x) as usize;
                pixels[index] = pack(
                    BADGE_RGB.2 * coverage,
                    BADGE_RGB.1 * coverage,
                    BADGE_RGB.0 * coverage,
                    coverage * 255.0,
                );
            }
        }
    }

    /// 用 GDI 把白色数字画到一张黑底蒙版位图上，后续按像素亮度取覆盖率。
    fn draw_label(mask: HBITMAP, label: &str) {
        let height = match label.chars().count() {
            1 => 22,
            2 => 20,
            _ => 14,
        };
        unsafe {
            let hdc = CreateCompatibleDC(None);
            let old_bitmap = SelectObject(hdc, mask.into());
            let font = CreateFontW(
                -height,
                0,
                0,
                0,
                FW_BOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                (DEFAULT_PITCH.0 as u32) | (FF_DONTCARE.0 as u32),
                w!("Segoe UI"),
            );
            if !font.0.is_null() {
                let old_font = SelectObject(hdc, font.into());
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, COLORREF(0x00FF_FFFF));
                let mut text: Vec<u16> = label.encode_utf16().collect();
                let mut rect = RECT {
                    left: 0,
                    top: 0,
                    right: ICON_SIZE,
                    bottom: ICON_SIZE,
                };
                DrawTextW(
                    hdc,
                    &mut text,
                    &mut rect,
                    DRAW_TEXT_FORMAT(DT_CENTER.0 | DT_VCENTER.0 | DT_SINGLELINE.0 | DT_NOCLIP.0),
                );
                SelectObject(hdc, old_font);
                let _ = DeleteObject(font.into());
            }
            SelectObject(hdc, old_bitmap);
            let _ = DeleteDC(hdc);
        }
    }

    /// 按蒙版覆盖率把白字合成到红底上（保持预乘 alpha）。
    fn blend_label(color: &mut [u32], mask: &[u32]) {
        for (dst, src) in color.iter_mut().zip(mask.iter()) {
            let coverage = ((*src >> 16) & 0xFF) as f32 / 255.0;
            if coverage <= 0.0 {
                continue;
            }
            let bg = *dst;
            let b = (bg & 0xFF) as f32;
            let g = ((bg >> 8) & 0xFF) as f32;
            let r = ((bg >> 16) & 0xFF) as f32;
            let a = ((bg >> 24) & 0xFF) as f32;
            let inv = 1.0 - coverage;
            *dst = pack(
                255.0 * coverage + b * inv,
                255.0 * coverage + g * inv,
                255.0 * coverage + r * inv,
                255.0 * coverage + a * inv,
            );
        }
    }

    fn pack(b: f32, g: f32, r: f32, a: f32) -> u32 {
        let byte = |value: f32| value.round().clamp(0.0, 255.0) as u32;
        (byte(a) << 24) | (byte(r) << 16) | (byte(g) << 8) | byte(b)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn preview_pixels(label: &str) -> Vec<u32> {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: ICON_SIZE,
                    biHeight: -ICON_SIZE,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            unsafe {
                let mut color_bits: *mut c_void = ptr::null_mut();
                let color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut color_bits, None, 0)
                    .expect("color DIB");
                let mut mask_bits: *mut c_void = ptr::null_mut();
                let mask = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut mask_bits, None, 0)
                    .expect("mask DIB");
                let n = (ICON_SIZE * ICON_SIZE) as usize;
                let color_pixels = std::slice::from_raw_parts_mut(color_bits.cast::<u32>(), n);
                let mask_pixels = std::slice::from_raw_parts_mut(mask_bits.cast::<u32>(), n);
                draw_circle(color_pixels);
                draw_label(mask, label);
                blend_label(color_pixels, mask_pixels);
                let out = color_pixels.to_vec();
                let _ = DeleteObject(color.into());
                let _ = DeleteObject(mask.into());
                out
            }
        }

        #[test]
        fn badge_pixels_include_white_digits() {
            let pixels = preview_pixels("8");
            let white = pixels
                .iter()
                .filter(|pixel| {
                    let b = **pixel & 0xFF;
                    let g = (**pixel >> 8) & 0xFF;
                    let r = (**pixel >> 16) & 0xFF;
                    let a = (**pixel >> 24) & 0xFF;
                    r == 255 && g == 255 && b == 255 && a == 255
                })
                .count();
            assert!(white > 20, "数字应绘制为白色像素：{white}");
        }

        #[test]
        fn badge_icon_is_created_and_destroyed() {
            let icon = create_badge_icon("8").expect("角标图标应创建成功");
            assert!(!icon.0.is_null());
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }

        #[test]
        fn circle_pixels_are_transparent_at_corners_and_red_at_center() {
            let mut pixels = vec![0u32; (ICON_SIZE * ICON_SIZE) as usize];
            draw_circle(&mut pixels);
            assert_eq!(pixels[0], 0, "左上角在圆外应透明");
            let center = pixels[((ICON_SIZE / 2) * ICON_SIZE + ICON_SIZE / 2) as usize];
            assert_eq!((center >> 24) & 0xFF, 255, "圆心不透明");
            assert_eq!((center >> 16) & 0xFF, 240, "圆心红色通道");
        }
    }
}

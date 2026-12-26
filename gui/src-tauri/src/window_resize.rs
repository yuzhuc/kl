#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn SetWindowPos(
        hwnd: isize,
        insert_after: isize,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
}

pub(crate) fn bounds(hwnd: isize) -> Result<(i32, i32, u32, u32), String> {
    let mut rect = Rect { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let width = u32::try_from(rect.right - rect.left).map_err(|_| "invalid window width".to_string())?;
    let height = u32::try_from(rect.bottom - rect.top).map_err(|_| "invalid window height".to_string())?;
    Ok((rect.left, rect.top, width, height))
}

pub(crate) fn set_bounds(hwnd: isize, x: i32, y: i32, width: u32, height: u32) -> Result<(), String> {
    let width = i32::try_from(width).map_err(|_| "window width is too large".to_string())?;
    let height = i32::try_from(height).map_err(|_| "window height is too large".to_string())?;
    if unsafe { SetWindowPos(hwnd, 0, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}
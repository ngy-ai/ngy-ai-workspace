//! 本地磁盘可用空间检查。
//!
//! 切回内嵌 S3 前要把远端数据拉回本地缓存，需要先确认目标数据目录所在卷有足够
//! 的剩余空间。Windows 走 `GetDiskFreeSpaceExW`，Unix 走 `statvfs`。

use std::path::{Path, PathBuf};

/// 返回 `path` 自身或最近的已存在上级目录。
pub fn nearest_existing(path: &Path) -> PathBuf {
    let mut current = Some(path);
    while let Some(candidate) = current {
        if candidate.exists() {
            return candidate.to_path_buf();
        }
        current = candidate.parent();
    }
    PathBuf::from(".")
}

/// 返回 `path` 所在卷当前可用的字节数。
///
/// # Errors
///
/// 路径无法访问或平台不支持时返回错误。
#[cfg(windows)]
pub fn available_space(path: &Path) -> std::io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::PCWSTR;

    let target = nearest_existing(path);
    let mut wide: Vec<u16> = target.as_os_str().encode_wide().collect();
    if wide.last() != Some(&0) {
        wide.push(0);
    }
    let mut available = 0u64;
    unsafe {
        GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut available), None, None)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
    }
    Ok(available)
}

/// 返回 `path` 所在卷当前可用的字节数。
///
/// # Errors
///
/// 路径无法访问或平台不支持时返回错误。
#[cfg(unix)]
pub fn available_space(path: &Path) -> std::io::Result<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let target = nearest_existing(path);
    let c_path = CString::new(target.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "路径包含空字符"))?;
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut stats) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok((stats.f_bavail as u64).saturating_mul(stats.f_frsize as u64))
}

/// 返回 `path` 所在卷当前可用的字节数。
///
/// # Errors
///
/// 路径无法访问或平台不支持时返回错误。
#[cfg(not(any(windows, unix)))]
pub fn available_space(_path: &Path) -> std::io::Result<u64> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "当前平台不支持检查磁盘空间",
    ))
}

/// 给卷一个稳定的身份，用于把同一卷上的空间需求合并后再校验。
pub fn volume_id(path: &Path) -> Option<String> {
    #[cfg(windows)]
    {
        let target = nearest_existing(path);
        let canonical = std::fs::canonicalize(&target).unwrap_or(target);
        canonical
            .components()
            .next()
            .map(|component| format!("{component:?}"))
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let target = nearest_existing(path);
        std::fs::metadata(&target)
            .ok()
            .map(|metadata| format!("dev:{}", metadata.dev()))
    }

    #[cfg(not(any(windows, unix)))]
    {
        let _ = path;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| value.as_nanos());
        std::env::temp_dir().join(format!("ngy-s3-disk-{name}-{}-{stamp}", std::process::id()))
    }

    #[test]
    fn nearest_existing_walks_up_to_an_existing_ancestor() {
        let root = temp_dir("ancestor");
        std::fs::create_dir_all(&root).unwrap();
        let nested = root.join("a").join("b").join("data.db");
        assert_eq!(nearest_existing(&nested), root);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn available_space_reports_a_positive_value_for_an_existing_directory() {
        let root = temp_dir("space");
        std::fs::create_dir_all(&root).unwrap();
        let available = available_space(&root).expect("应能读取磁盘可用空间");
        assert!(available > 0, "临时目录所在卷应还有可用空间");
        assert!(volume_id(&root).is_some(), "应能识别卷身份");
        std::fs::remove_dir_all(&root).ok();
    }
}

//! 钉钉 Windows 客户端 V3 数据目录（`*_v3/DBFiles/*.db`）的页级解密。
//!
//! 算法与社区公开的 dingwave-V3 方案一致：
//! 1. `PBKDF2-HMAC-SHA1(password = uid + salt, salt = "666DingT", 1000 次, 32 字节)`；
//! 2. 对 32 字节结果取 MD5，十六进制串的前 16 个字符作为 AES-128 密钥（ASCII 字节）；
//! 3. 数据库按 4096 字节页、WAL 按 24 字节帧头 + 4096 字节页，用 AES-128-ECB 逐页解密。
//!
//! 注意：钉钉 WAL 帧头里的校验和是按**加密后的页数据**算出来的（与帧头前 8 字节、
//! 上一帧的累计值一起）。解密后页内容变了，必须按解密后的页重新计算并回写每帧的
//! 累计校验和，否则 SQLite 会判定整段 WAL 校验失败而直接忽略，只看到主库里的旧数据。

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

use aes::Aes128;
use aes::cipher::BlockDecrypt;
use aes::cipher::generic_array::GenericArray;
use md5::{Digest, Md5};
use sha1::Sha1;

/// 钉钉数据库页大小（字节）。
pub const PAGE_SIZE: usize = 4096;
/// WAL 文件头长度。
pub const WAL_HEADER_LEN: usize = 32;
/// WAL 帧头长度（24 字节帧头 + 1 页数据）。
pub const WAL_FRAME_HEADER_LEN: usize = 24;

const KDF_SALT: &[u8] = b"666DingT";
const KDF_ITERATIONS: u32 = 1000;

/// 由钉钉账号的纯数字 uid 与 `user_config` 中的 salt 派生 AES-128 密钥。
pub fn derive_key(uid: &str, salt: &str) -> [u8; 16] {
    let mut derived = [0u8; 32];
    let password = format!("{uid}{salt}");
    pbkdf2::pbkdf2_hmac::<Sha1>(password.as_bytes(), KDF_SALT, KDF_ITERATIONS, &mut derived);

    let digest = Md5::digest(derived);
    let mut hex = String::with_capacity(32);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }

    let mut key = [0u8; 16];
    key.copy_from_slice(&hex.as_bytes()[..16]);
    key
}

/// 原地逐块（16 字节）解密缓冲区；不足 16 字节的尾部保持原样。
pub fn decrypt_in_place(cipher: &Aes128, buf: &mut [u8]) {
    let whole = buf.len() - (buf.len() % 16);
    for block in buf[..whole].chunks_exact_mut(16) {
        cipher.decrypt_block(GenericArray::from_mut_slice(block));
    }
}

/// 解密主数据库文件：按流式分块读取、逐 16 字节块原地解密后写出。
pub fn decrypt_database(cipher: &Aes128, src: &Path, dst: &Path) -> io::Result<()> {
    let mut reader = BufReader::with_capacity(4 << 20, File::open(src)?);
    let mut writer = BufWriter::with_capacity(4 << 20, File::create(dst)?);
    // 1 MiB 缓冲，16 的整数倍，保证每个块都能独立解密。
    let mut buf = vec![0u8; PAGE_SIZE * 256];
    loop {
        let filled = read_full(&mut reader, &mut buf)?;
        if filled == 0 {
            break;
        }
        decrypt_in_place(cipher, &mut buf[..filled]);
        writer.write_all(&buf[..filled])?;
        if filled < buf.len() {
            break;
        }
    }
    writer.flush()
}

/// WAL 魔数：SQLite WAL 文件头的前 4 字节（大端/小端校验和格式）。
pub fn is_plain_wal_magic(header: &[u8]) -> bool {
    header.len() >= 4 && matches!(&header[..4], b"\x37\x7f\x06\x82" | b"\x37\x7f\x06\x83")
}

/// WAL 校验和用的字节序：魔数 `0x377f0682` 为小端字、`0x377f0683` 为大端字。
fn wal_checksum_little_endian(header: &[u8]) -> Option<bool> {
    match header.get(..4)? {
        b"\x37\x7f\x06\x82" => Some(true),
        b"\x37\x7f\x06\x83" => Some(false),
        _ => None,
    }
}

/// 按 SQLite WAL 的累计算法更新校验和（每次吃 8 字节为一对大端/小端 u32）。
fn wal_checksum(mut s0: u32, mut s1: u32, data: &[u8], little_endian: bool) -> (u32, u32) {
    for pair in data.chunks_exact(8) {
        let (x0, x1) = if little_endian {
            (
                u32::from_le_bytes([pair[0], pair[1], pair[2], pair[3]]),
                u32::from_le_bytes([pair[4], pair[5], pair[6], pair[7]]),
            )
        } else {
            (
                u32::from_be_bytes([pair[0], pair[1], pair[2], pair[3]]),
                u32::from_be_bytes([pair[4], pair[5], pair[6], pair[7]]),
            )
        };
        s0 = s0.wrapping_add(x0).wrapping_add(s1);
        s1 = s1.wrapping_add(x1).wrapping_add(s0);
    }
    (s0, s1)
}

/// 解密 WAL 文件：32 字节文件头保持明文，每个帧的 24 字节帧头保持明文，
/// 仅对随后的 4096 字节页做 ECB 解密；随后按解密后的页重算帧校验和并写回帧头。
pub fn decrypt_wal(cipher: &Aes128, src: &Path, dst: &Path) -> io::Result<()> {
    let mut reader = BufReader::with_capacity(1 << 20, File::open(src)?);
    let mut header = [0u8; WAL_HEADER_LEN];
    let n = read_full(&mut reader, &mut header)?;
    let Some(little_endian) = (n == WAL_HEADER_LEN)
        .then(|| wal_checksum_little_endian(&header))
        .flatten()
    else {
        // 不是明文头的 WAL 无法按页解密，交给调用方忽略。
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unexpected WAL header",
        ));
    };
    let page_size = u32::from_be_bytes([header[8], header[9], header[10], header[11]]) as usize;
    if !(512..=65536).contains(&page_size) || !page_size.is_power_of_two() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unexpected WAL page size",
        ));
    }

    let mut writer = BufWriter::with_capacity(1 << 20, File::create(dst)?);
    writer.write_all(&header)?;

    // 累计校验和从文件头里记录的校验和开始（帧头里存的是大端）。
    let mut s0 = u32::from_be_bytes([header[24], header[25], header[26], header[27]]);
    let mut s1 = u32::from_be_bytes([header[28], header[29], header[30], header[31]]);

    let mut frame_header = [0u8; WAL_FRAME_HEADER_LEN];
    let mut page = vec![0u8; page_size];
    loop {
        let nh = read_full(&mut reader, &mut frame_header)?;
        if nh == 0 {
            break;
        }
        if nh < WAL_FRAME_HEADER_LEN {
            // 尾部不完整的帧头原样保留，SQLite 会忽略校验不通过的尾部。
            writer.write_all(&frame_header[..nh])?;
            break;
        }
        let np = read_full(&mut reader, &mut page)?;
        decrypt_in_place(cipher, &mut page[..np]);
        if np == page_size {
            // 帧头前 8 字节（页号、提交后的库页数）+ 解密后的页内容。
            (s0, s1) = wal_checksum(s0, s1, &frame_header[..8], little_endian);
            (s0, s1) = wal_checksum(s0, s1, &page, little_endian);
            frame_header[16..20].copy_from_slice(&s0.to_be_bytes());
            frame_header[20..24].copy_from_slice(&s1.to_be_bytes());
        }
        writer.write_all(&frame_header)?;
        writer.write_all(&page[..np])?;
        if np < page_size {
            break;
        }
    }
    writer.flush()
}

fn read_full<R: Read>(reader: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::{BlockEncrypt, KeyInit};

    #[test]
    fn key_is_16_ascii_hex_chars() {
        let key = derive_key("123456789", "0123456789abcdef0123456789abcdef");
        assert_eq!(key.len(), 16);
        assert!(key.iter().all(u8::is_ascii_hexdigit));
    }

    #[test]
    fn decrypt_is_inverse_of_encrypt() {
        let key = derive_key("123456789", "salt");
        let cipher = Aes128::new(GenericArray::from_slice(&key));
        let mut data: Vec<u8> = (0..PAGE_SIZE).map(|i| (i % 251) as u8).collect();
        let original = data.clone();
        for block in data.chunks_exact_mut(16) {
            cipher.encrypt_block(GenericArray::from_mut_slice(block));
        }
        assert_ne!(data, original);
        decrypt_in_place(&cipher, &mut data);
        assert_eq!(data, original);
    }

    #[test]
    fn decrypt_database_roundtrip_with_partial_tail() {
        let key = derive_key("123456789", "salt");
        let cipher = Aes128::new(GenericArray::from_slice(&key));
        let dir =
            std::env::temp_dir().join(format!("ngy-dingtalk-crypto-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src.db");
        let dst = dir.join("dst.db");

        let expected: Vec<u8> = (0..PAGE_SIZE + 7).map(|i| (i % 199) as u8).collect();
        let mut encrypted = expected.clone();
        let (head, tail) = encrypted.split_at_mut(PAGE_SIZE);
        for block in head.chunks_exact_mut(16) {
            cipher.encrypt_block(GenericArray::from_mut_slice(block));
        }
        // tail 原样保留（非 16 字节对齐的尾部不解密）
        let _ = tail;
        std::fs::write(&src, &encrypted).unwrap();

        decrypt_database(&cipher, &src, &dst).unwrap();
        let decrypted = std::fs::read(&dst).unwrap();
        assert_eq!(decrypted, expected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wal_magic_matches_sqlite_constants() {
        assert!(is_plain_wal_magic(b"\x37\x7f\x06\x82rest"));
        assert!(is_plain_wal_magic(b"\x37\x7f\x06\x83rest"));
        assert!(!is_plain_wal_magic(&[0u8; 32]));
    }

    #[test]
    fn decrypt_wal_recomputes_checksums_so_sqlite_replays_new_data() {
        use rusqlite::Connection;

        let dir =
            std::env::temp_dir().join(format!("ngy-dingtalk-wal-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // 1. 用真实 SQLite 生成一份还在 WAL 里（尚未 checkpoint）的库。
        let plain_db = dir.join("plain.db");
        let conn = Connection::open(&plain_db).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        conn.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        conn.execute_batch(
            "CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT);
             INSERT INTO t(v) VALUES ('in-wal');",
        )
        .unwrap();
        let plain_wal = dir.join("plain.db-wal");
        let db_bytes = std::fs::read(&plain_db).unwrap();
        let wal_bytes = std::fs::read(&plain_wal).unwrap();
        assert!(wal_bytes.len() > WAL_HEADER_LEN + WAL_FRAME_HEADER_LEN);

        // 2. 模拟钉钉：页内容 AES-ECB 加密，WAL 帧校验和按加密后的页计算。
        let key = derive_key("123456789", "salt");
        let cipher = Aes128::new(GenericArray::from_slice(&key));
        let encrypt_blocks = |bytes: &mut [u8]| {
            for block in bytes.chunks_exact_mut(16) {
                cipher.encrypt_block(GenericArray::from_mut_slice(block));
            }
        };

        let mut enc_db_bytes = db_bytes;
        encrypt_blocks(&mut enc_db_bytes);
        let enc_db = dir.join("enc.db");
        std::fs::write(&enc_db, &enc_db_bytes).unwrap();

        let mut enc_wal_bytes = wal_bytes;
        let little_endian = wal_checksum_little_endian(&enc_wal_bytes).unwrap();
        let page_size =
            u32::from_be_bytes(enc_wal_bytes[8..12].try_into().unwrap()) as usize;
        let mut s0 = u32::from_be_bytes(enc_wal_bytes[24..28].try_into().unwrap());
        let mut s1 = u32::from_be_bytes(enc_wal_bytes[28..32].try_into().unwrap());
        let mut offset = WAL_HEADER_LEN;
        while offset + WAL_FRAME_HEADER_LEN + page_size <= enc_wal_bytes.len() {
            let frame = offset..offset + WAL_FRAME_HEADER_LEN + page_size;
            encrypt_blocks(&mut enc_wal_bytes[offset + WAL_FRAME_HEADER_LEN..frame.end]);
            (s0, s1) = wal_checksum(
                s0,
                s1,
                &enc_wal_bytes[offset..offset + 8],
                little_endian,
            );
            (s0, s1) = wal_checksum(
                s0,
                s1,
                &enc_wal_bytes[offset + WAL_FRAME_HEADER_LEN..frame.end],
                little_endian,
            );
            enc_wal_bytes[offset + 16..offset + 20].copy_from_slice(&s0.to_be_bytes());
            enc_wal_bytes[offset + 20..offset + 24].copy_from_slice(&s1.to_be_bytes());
            offset += WAL_FRAME_HEADER_LEN + page_size;
        }
        let enc_wal = dir.join("enc.db-wal");
        std::fs::write(&enc_wal, &enc_wal_bytes).unwrap();
        drop(conn);

        // 3. 解密回 SQLite 能识别的库 + WAL：必须能看到只存在于 WAL 里的行。
        let out_db = dir.join("out.db");
        let out_wal = dir.join("out.db-wal");
        decrypt_database(&cipher, &enc_db, &out_db).unwrap();
        decrypt_wal(&cipher, &enc_wal, &out_wal).unwrap();

        let replayed = Connection::open(&out_db).unwrap();
        let value: String = replayed
            .query_row("SELECT v FROM t", [], |row| row.get(0))
            .unwrap();
        assert_eq!(value, "in-wal");
        drop(replayed);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

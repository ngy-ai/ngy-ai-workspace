//! 工具目录：分类、名称、说明与图标。

use gpui_kit::assets::IconName;

/// 首页分类筛选。`All` 只用于筛选，不归属任何具体工具。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    All,
    DevTools,
    Encrypt,
    Other,
}

impl Category {
    /// 工具栏里的固定顺序。
    pub const FILTERS: [Category; 4] = [Self::All, Self::DevTools, Self::Encrypt, Self::Other];

    /// 首页按分类分组时展示的固定顺序。
    pub const SECTIONS: [Category; 3] = [Self::DevTools, Self::Encrypt, Self::Other];

    pub fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::DevTools => "dev-tools",
            Self::Encrypt => "encrypt",
            Self::Other => "other",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::DevTools => "开发工具",
            Self::Encrypt => "加密解密",
            Self::Other => "其它工具",
        }
    }
}

/// 一个内置工具。顺序与旧版 `ngy-toy-tools` 的工具列表一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolId {
    Timestamp,
    Json,
    Unicode,
    Uuid,
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Hmac,
    Crc32,
    Base64,
    Url,
    Hex,
}

impl ToolId {
    pub const ALL: [ToolId; 13] = [
        Self::Timestamp,
        Self::Json,
        Self::Unicode,
        Self::Uuid,
        Self::Md5,
        Self::Sha1,
        Self::Sha256,
        Self::Sha512,
        Self::Hmac,
        Self::Crc32,
        Self::Base64,
        Self::Url,
        Self::Hex,
    ];

    /// 稳定标识，不随界面文案变化。
    pub fn key(self) -> &'static str {
        match self {
            Self::Timestamp => "timestamp",
            Self::Json => "json",
            Self::Unicode => "unicode",
            Self::Uuid => "uuid",
            Self::Md5 => "md5",
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
            Self::Sha512 => "sha512",
            Self::Hmac => "hmac",
            Self::Crc32 => "crc32",
            Self::Base64 => "base64",
            Self::Url => "url",
            Self::Hex => "hex",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Timestamp => "时间戳转换",
            Self::Json => "JSON 格式化",
            Self::Unicode => "Unicode 转换",
            Self::Uuid => "UUID 生成",
            Self::Md5 => "MD5 在线加密",
            Self::Sha1 => "SHA1 哈希",
            Self::Sha256 => "SHA256 哈希",
            Self::Sha512 => "SHA512 哈希",
            Self::Hmac => "HMAC-SHA256",
            Self::Crc32 => "CRC32 校验",
            Self::Base64 => "Base64 编解码",
            Self::Url => "URL 编解码",
            Self::Hex => "Hex 编解码",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Timestamp => "Unix 时间戳与日期互转",
            Self::Json => "美化、压缩与转义转换",
            Self::Unicode => "中文与 Unicode 编码互转",
            Self::Uuid => "生成 UUID v4",
            Self::Md5 => "输入字符串生成 MD5",
            Self::Sha1 => "输入文本生成 SHA1",
            Self::Sha256 => "输入文本生成 SHA256",
            Self::Sha512 => "输入文本生成 SHA512",
            Self::Hmac => "带密钥的消息摘要",
            Self::Crc32 => "计算文本的 CRC32",
            Self::Base64 => "Base64 编码与解码",
            Self::Url => "百分号编码与解码",
            Self::Hex => "十六进制编码与解码",
        }
    }

    pub fn category(self) -> Category {
        match self {
            Self::Timestamp | Self::Json | Self::Unicode | Self::Uuid => Category::DevTools,
            Self::Md5
            | Self::Sha1
            | Self::Sha256
            | Self::Sha512
            | Self::Hmac
            | Self::Crc32
            | Self::Base64
            | Self::Url
            | Self::Hex => Category::Encrypt,
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Timestamp => IconName::Clock,
            Self::Json => IconName::Braces,
            Self::Unicode => IconName::Languages,
            Self::Uuid => IconName::FingerprintPattern,
            Self::Md5 => IconName::Hash,
            Self::Sha1 => IconName::Shield,
            Self::Sha256 => IconName::ShieldCheck,
            Self::Sha512 => IconName::LockKeyhole,
            Self::Hmac => IconName::KeyRound,
            Self::Crc32 => IconName::ScanSearch,
            Self::Base64 => IconName::Package,
            Self::Url => IconName::Link2,
            Self::Hex => IconName::Binary,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Category, ToolId};

    #[test]
    fn every_tool_has_a_unique_key_and_a_filterable_category() {
        let mut keys = std::collections::HashSet::new();
        for tool in ToolId::ALL {
            assert!(keys.insert(tool.key()), "重复的工具标识：{}", tool.key());
            assert_ne!(tool.category(), Category::All);
            assert!(!tool.label().is_empty());
            assert!(!tool.description().is_empty());
        }
        assert_eq!(keys.len(), ToolId::ALL.len());
    }
}

//! 输入解析：只识别 BV 号与标准视频 URL，`?p=N` 从 1 开始。
//! 短链与批量导入按计划后置。解析为纯函数，不依赖网络。
//! 导入口径：显式 `?p=N` 导入该分 P；BV 号或未写 `?p` 缺省导入第一 P。

use crate::error::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub bvid: String,
    /// 导入的分 P（1 起始）：显式 `?p=N` 取 N，否则缺省 1。
    pub part: usize,
    /// 链接里显式写了 `?p=N`；为后续「导入全部」入口保留语义。
    pub explicit_part: bool,
}

pub fn parse_input(input: &str) -> Result<Input, Error> {
    let trimmed = input.trim();
    if is_bvid(trimmed) {
        return Ok(Input { bvid: trimmed.to_owned(), part: 1, explicit_part: false });
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or(Error::InvalidInput)?;
    let (authority, path_and_query) = rest.split_once('/').ok_or(Error::InvalidInput)?;
    if !matches!(
        authority.split(':').next(),
        Some("www.bilibili.com" | "bilibili.com" | "m.bilibili.com")
    ) {
        return Err(Error::InvalidInput);
    }
    let (path, query) = path_and_query
        .split_once('?')
        .map(|(p, q)| (p, Some(q)))
        .unwrap_or((path_and_query, None));
    let mut segments = path.split('/').filter(|s| !s.is_empty());
    if segments.next() != Some("video") {
        return Err(Error::InvalidInput);
    }
    let bvid = segments.next().filter(|id| is_bvid(id)).ok_or(Error::InvalidInput)?;
    let raw = path.strip_prefix("video/").unwrap_or(path);
    let _ = raw; // 保留原路径语义，分 P 统一从 query 读取
    let explicit = query.and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("p=")));
    let part = match explicit {
        Some(value) => value.parse::<usize>().ok().filter(|n| *n > 0).ok_or(Error::InvalidInput)?,
        None => 1,
    };
    Ok(Input { bvid: bvid.to_owned(), part, explicit_part: explicit.is_some() })
}

pub(crate) fn is_bvid(id: &str) -> bool {
    id.len() == 12 && id.starts_with("BV") && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// 从输入里取出 BV 号（不关心分 P）。用于第一 P 缓存这类只需要视频身份的场合。
pub(crate) fn bvid_of(input: &str) -> Result<String, Error> {
    parse_input(input).map(|parsed| parsed.bvid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_bv_and_standard_links() {
        assert_eq!(parse_input(" BV1na4y1V7so ").unwrap(), Input { bvid: "BV1na4y1V7so".into(), part: 1, explicit_part: false });
        assert_eq!(
            parse_input("https://www.bilibili.com/video/BV1na4y1V7so/?p=2").unwrap(),
            Input { bvid: "BV1na4y1V7so".into(), part: 2, explicit_part: true }
        );
        let p3 = parse_input("http://m.bilibili.com/video/BV1na4y1V7so?p=3&t=1").unwrap();
        assert_eq!(p3.part, 3);
        assert!(p3.explicit_part);
    }

    #[test]
    fn rejects_bad_hosts_and_parts() {
        assert_eq!(parse_input("https://bilibili.com.example/video/BV1na4y1V7so"), Err(Error::InvalidInput));
        assert_eq!(parse_input("https://example.com/video/BV1na4y1V7so"), Err(Error::InvalidInput));
        assert_eq!(parse_input("https://www.bilibili.com/video/BV1na4y1V7so?p=0"), Err(Error::InvalidInput));
        assert_eq!(parse_input("https://www.bilibili.com/video/BV1na4y1V7so?p=abc"), Err(Error::InvalidInput));
        assert_eq!(parse_input("BV1na4y1V7s"), Err(Error::InvalidInput));
        assert_eq!(parse_input(""), Err(Error::InvalidInput));
    }
}

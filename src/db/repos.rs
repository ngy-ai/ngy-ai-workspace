//! 仓库表的读写。
//!
//! 分页、搜索、按分类筛选都在这里落成 SQL：列表只取当前这一页，不必把整个库
//! 读进内存再筛。`Library` 负责把「分类名」这类东西解析成 id，这里只管拼条件。

use std::collections::HashMap;

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

use super::DbResult;
use crate::repos::model::{
    CategoryScope, Repo, RepoId, RepoQuerySpec, RepoSort, SearchScope, SortDirection,
};

/// 读仓库时的列顺序，`read_row` 按下标取值，两处必须一起改。
const SELECT_COLUMNS: &str = "r.full_name, r.url, r.description, r.description_zh, \
     r.discovered_at, r.created_at, r.source, r.language, r.stars, r.category_id";

/// 列表的排序：发现时间倒序，同一秒入库的按名字排——翻页需要一个稳定的全序，
/// 否则同一条记录可能在两页里各出现一次。
///
/// `load_all`（启动时整库进内存）仍然用它；分页查询按 `RepoQuerySpec` 里的
/// 维度与方向现算（见 [`sort_order`]）。
const ORDER_BY: &str = "ORDER BY r.discovered_at DESC, r.full_name ASC";

/// 把选定的排序维度与方向落成 `ORDER BY` 子句。
///
/// 统一规则：**未知值恒排末尾（升序、降序都一样）**——创建时间还没补到的仓库不该
/// 冒充「最老」、没有 star 的也不该冒充「最少」。两个手段配合：
///
/// - 主列用 `ifnull` 把 NULL 折成参与比较的占位（语言/来源折空串、star 折 -1），
///   在已知值组内随方向正常排序；
/// - 可空维度前面再挂一列 `(值 IS NULL) ASC` 分组：非 NULL 组（0）永远在 NULL 组（1）
///   前面，跟主列方向无关，于是「未知」两个方向都落在最后。
///
/// 恒非空的维度（发现时间、名字）没有未知值，也就不加分组列。
///
/// 结尾都带 `r.id ASC` 作 tiebreaker：同值打平时没有全序，同一条记录可能在两页里
/// 各出现一次。
fn sort_order(spec: &RepoQuerySpec) -> String {
    let direction = match spec.direction {
        SortDirection::Asc => "ASC",
        SortDirection::Desc => "DESC",
    };
    // (分组列, 主列)；`None` 分组列表示该维度恒非空、不需要「未知垫底」的分组。
    // 用 `(col IS NULL)` 而不是裸常数 0/1：裸常数会被 SQLite 当成结果列下标。
    let (grouping, column) = match spec.sort {
        RepoSort::Discovered => (None, "r.discovered_at"),
        RepoSort::Name => (None, "r.full_name"),
        RepoSort::Language => (Some("(r.language IS NULL)"), "ifnull(r.language, '')"),
        RepoSort::Stars => (Some("(r.stars IS NULL)"), "ifnull(r.stars, -1)"),
        RepoSort::Created => (Some("(r.created_at IS NULL)"), "r.created_at"),
        RepoSort::Source => (Some("(r.source IS NULL)"), "ifnull(r.source, '')"),
    };
    match grouping {
        Some(grouping) => {
            format!("ORDER BY {grouping} ASC, {column} {direction}, r.id ASC")
        }
        None => format!("ORDER BY {column} {direction}, r.id ASC"),
    }
}

fn read_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Repo> {
    Ok(Repo {
        full_name: row.get(0)?,
        url: row.get(1)?,
        description: row.get(2)?,
        description_zh: row.get(3)?,
        discovered_at: row.get(4)?,
        created_at: row.get(5)?,
        source: row.get(6)?,
        language: row.get(7)?,
        stars: row.get::<_, Option<i64>>(8)?.map(|value| value as u64),
        category_id: row.get(9)?,
        tags: Vec::new(),
    })
}

/// 把一批仓库的标签一次性取出来补上。
///
/// 单独一次查询而不是在仓库查询里 `join` 出来：标签的顺序由词表决定，
/// 用 `group_concat` 拼字符串就没法保证顺序了。
fn attach_tags(conn: &Connection, repos: &mut [Repo]) -> DbResult<()> {
    if repos.is_empty() {
        return Ok(());
    }

    let placeholders = vec!["?"; repos.len()].join(",");
    let sql = format!(
        "SELECT rt.repo_id, t.name FROM repo_tags rt
         JOIN tags t ON t.id = rt.tag_id
         WHERE rt.repo_id IN ({placeholders})
         ORDER BY t.position, t.id"
    );
    let ids: Vec<String> = repos.iter().map(Repo::id).collect();

    let mut by_repo: HashMap<String, Vec<String>> = HashMap::new();
    let mut statement = conn.prepare(&sql)?;
    let rows = statement.query_map(params_from_iter(ids.iter()), |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (repo_id, tag) = row?;
        by_repo.entry(repo_id).or_default().push(tag);
    }

    for repo in repos.iter_mut() {
        repo.tags = by_repo.remove(&repo.id()).unwrap_or_default();
    }
    Ok(())
}

/// 读出整个库。启动时用一次，之后所有查询都走分页那条路。
pub fn load_all(conn: &Connection) -> DbResult<Vec<Repo>> {
    let sql = format!("SELECT {SELECT_COLUMNS} FROM repos r {ORDER_BY}");
    let mut statement = conn.prepare(&sql)?;
    let rows = statement.query_map([], read_row)?;
    let mut repos: Vec<Repo> = rows.collect::<rusqlite::Result<_>>()?;
    attach_tags(conn, &mut repos)?;
    Ok(repos)
}

pub fn count(conn: &Connection) -> DbResult<usize> {
    let total: i64 = conn.query_row("SELECT count(*) FROM repos", [], |row| row.get(0))?;
    Ok(total as usize)
}

/// 取一页仓库，附带「符合条件的总数」。
pub fn query_page(conn: &Connection, spec: &RepoQuerySpec) -> DbResult<(Vec<Repo>, usize)> {
    let (where_clause, filter_params) = build_filter(spec);

    let total: i64 = conn.query_row(
        &format!("SELECT count(*) FROM repos r {where_clause}"),
        params_from_iter(filter_params.iter()),
        |row| row.get(0),
    )?;

    let mut page_params = filter_params;
    page_params.push(Value::Integer(spec.limit as i64));
    page_params.push(Value::Integer(spec.offset as i64));

    let order_by = sort_order(spec);
    let sql =
        format!("SELECT {SELECT_COLUMNS} FROM repos r {where_clause} {order_by} LIMIT ? OFFSET ?");
    let mut statement = conn.prepare(&sql)?;
    let rows = statement.query_map(params_from_iter(page_params.iter()), read_row)?;
    let mut repos: Vec<Repo> = rows.collect::<rusqlite::Result<_>>()?;
    attach_tags(conn, &mut repos)?;

    Ok((repos, total as usize))
}

/// 当前条件下**全部**匹配的仓库 id，顺序跟列表一致。
///
/// 「全选」要选的是筛出来的整批，不是当前这一页：分页只是取的时候分，用户说的
/// 「这些」是全部。所以这条查询刻意不带 `LIMIT/OFFSET`——`spec` 里那两个字段
/// 在这里没有意义。
pub fn ids_matching(conn: &Connection, spec: &RepoQuerySpec) -> DbResult<Vec<RepoId>> {
    let (where_clause, filter_params) = build_filter(spec);

    let order_by = sort_order(spec);
    let sql = format!("SELECT r.id FROM repos r {where_clause} {order_by}");
    let mut statement = conn.prepare(&sql)?;
    let rows = statement.query_map(params_from_iter(filter_params.iter()), |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// 把筛选条件拼成 `WHERE` 子句与对应的位置参数。
///
/// 只用无名 `?`：sqlite 的编号参数可以复用，但那样参数集合就必须跟着编号走，
/// 混着 `params_from_iter` 容易错位。重复的值多传几次更不容易写错。
fn build_filter(spec: &RepoQuerySpec) -> (String, Vec<Value>) {
    let mut conditions: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();

    match &spec.category {
        CategoryScope::All => {}
        CategoryScope::Uncategorized => conditions.push("r.category_id IS NULL".to_string()),
        CategoryScope::Subtrees(ids) => {
            if ids.is_empty() {
                // 筛选的是一个已经不存在的分类。宁可一条都不匹配，也不要静默退回「全部」——
                // 那会让用户以为筛选没生效。
                conditions.push("0".to_string());
            } else {
                let list = vec!["?"; ids.len()].join(",");
                conditions.push(format!("r.category_id IN ({list})"));
                params.extend(ids.iter().map(|id| Value::Integer(*id)));
            }
        }
    }

    if let Some(language) = &spec.language {
        // 精确相等而不是 LIKE：语言名是枚举值，`Go` 不该把 `Gosu` 也捞进来。
        conditions.push("r.language = ?".to_string());
        params.push(Value::Text(language.clone()));
    }

    if let Some(from) = spec.created.from {
        // `created_at IS NULL` 的仓库在任何比较里都不成立，正好被筛掉：
        // 创建时间未知的仓库不该冒充「某个时间之后创建的」。
        conditions.push("r.created_at >= ?".to_string());
        params.push(Value::Integer(from));
    }

    if let Some(to) = spec.created.to {
        conditions.push("r.created_at <= ?".to_string());
        params.push(Value::Integer(to));
    }

    for tag in &spec.tags {
        // 每个标签一个 EXISTS，几个标签就是「几个都得挂上」。比 `IN` 再数一遍
        // 更好读，参数顺序也跟标签顺序一一对得上。
        conditions.push(
            "EXISTS (SELECT 1 FROM repo_tags rt JOIN tags t ON t.id = rt.tag_id \
             WHERE rt.repo_id = r.id AND t.name_key = ?)"
                .to_string(),
        );
        params.push(Value::Text(tag.clone()));
    }

    if let Some(pattern) = &spec.search {
        let mut parts: Vec<String> = Vec::new();
        // 每拼进去一个 `LIKE ?` 就记一笔，最后按这个数把同一个模式推几次。
        // 之前这里写死 5，加了范围之后条数不再固定，数着拼才不会错位。
        let mut like_count = 0usize;
        // 分类命中走的是 id 集合而不是 LIKE，单独记一笔。
        let mut uses_categories = false;
        // 单搜分类时一个分类都没命中就是「没有结果」，不能被当成「不限」。
        let mut needs_category = false;

        match spec.search_scope {
            SearchScope::All => {
                // 全字段：名称、原文/汉语描述、语言、标签、分类，任一命中就算。
                parts.push("r.full_name LIKE ? ESCAPE '\\'".to_string());
                parts.push("ifnull(r.description, '') LIKE ? ESCAPE '\\'".to_string());
                parts.push("ifnull(r.description_zh, '') LIKE ? ESCAPE '\\'".to_string());
                parts.push("ifnull(r.language, '') LIKE ? ESCAPE '\\'".to_string());
                parts.push(
                    "EXISTS (SELECT 1 FROM repo_tags rt JOIN tags t ON t.id = rt.tag_id \
                     WHERE rt.repo_id = r.id AND t.name_key LIKE ? ESCAPE '\\')"
                        .to_string(),
                );
                like_count += 5;
                uses_categories = true;
            }
            SearchScope::Name => {
                parts.push("r.full_name LIKE ? ESCAPE '\\'".to_string());
                like_count += 1;
            }
            SearchScope::Description => {
                parts.push("ifnull(r.description, '') LIKE ? ESCAPE '\\'".to_string());
                parts.push("ifnull(r.description_zh, '') LIKE ? ESCAPE '\\'".to_string());
                like_count += 2;
            }
            SearchScope::Category => {
                uses_categories = true;
                needs_category = true;
            }
            SearchScope::Tag => {
                parts.push(
                    "EXISTS (SELECT 1 FROM repo_tags rt JOIN tags t ON t.id = rt.tag_id \
                     WHERE rt.repo_id = r.id AND t.name_key LIKE ? ESCAPE '\\')"
                        .to_string(),
                );
                like_count += 1;
            }
        }

        if uses_categories {
            if spec.search_categories.is_empty() {
                if needs_category {
                    parts.push("0".to_string());
                }
            } else {
                let list = vec!["?"; spec.search_categories.len()].join(",");
                parts.push(format!("r.category_id IN ({list})"));
            }
        }

        if !parts.is_empty() {
            conditions.push(format!("({})", parts.join(" OR ")));
            for _ in 0..like_count {
                params.push(Value::Text(pattern.clone()));
            }
            // 只有走分类的范围才会把命中的分类 id 推进参数；别的范围即使调用方
            // 传了也不能推，否则占位符对不上。
            if uses_categories {
                params.extend(spec.search_categories.iter().map(|id| Value::Integer(*id)));
            }
        }
    }

    if conditions.is_empty() {
        (String::new(), params)
    } else {
        (format!("WHERE {}", conditions.join(" AND ")), params)
    }
}

/// 把用户输入的搜索词收成一个 `LIKE` 模式。
///
/// `%` 和 `_` 在 `LIKE` 里是通配符，必须先转义——否则搜 `a_b` 会顺带把 `axb`
/// 也搜出来，搜 `50%` 更是把整个库都捞回来。调用方负责先把词转成小写。
pub fn like_pattern(raw: &str) -> String {
    let mut pattern = String::with_capacity(raw.len() + 2);
    pattern.push('%');
    for ch in raw.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}

/// 还缺描述或创建时间的仓库，最新的排在前面。
pub fn pending_metadata(conn: &Connection, limit: usize) -> DbResult<Vec<RepoId>> {
    let mut statement = conn.prepare(&format!(
        "SELECT id FROM repos r
         WHERE trim(ifnull(description, '')) = '' OR created_at IS NULL
         {ORDER_BY} LIMIT ?"
    ))?;
    let rows = statement.query_map([limit as i64], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn count_pending_metadata(conn: &Connection) -> DbResult<usize> {
    let total: i64 = conn.query_row(
        "SELECT count(*) FROM repos
         WHERE trim(ifnull(description, '')) = '' OR created_at IS NULL",
        [],
        |row| row.get(0),
    )?;
    Ok(total as usize)
}

/// 插入一个仓库与它的标签。已经存在时什么都不做并返回 `false`。
pub fn insert(conn: &Connection, repo: &Repo, tag_ids: &[i64]) -> DbResult<bool> {
    let changed = conn.execute(
        "INSERT OR IGNORE INTO repos
            (id, full_name, url, description, description_zh, discovered_at,
             created_at, source, language, stars, category_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            repo.id(),
            repo.full_name,
            repo.url,
            repo.description.as_deref(),
            repo.description_zh.as_deref(),
            repo.discovered_at,
            repo.created_at,
            repo.source.as_deref(),
            repo.language.as_deref(),
            repo.stars.map(|stars| stars as i64),
            repo.category_id,
        ],
    )?;
    if changed == 0 {
        return Ok(false);
    }
    set_tags(conn, &repo.id(), tag_ids)?;
    Ok(true)
}

pub fn delete(conn: &Connection, id: &str) -> DbResult<bool> {
    Ok(conn.execute("DELETE FROM repos WHERE id = ?", [id])? > 0)
}

/// 写入人工填写的汉语描述；`None` 表示清除。
pub fn set_description_zh(conn: &Connection, id: &str, text: Option<&str>) -> DbResult<bool> {
    let changed = conn.execute(
        "UPDATE repos SET description_zh = ? WHERE id = ?",
        params![text, id],
    )?;
    Ok(changed > 0)
}

/// 给出仓库定分类；`None` 表示移回未分类。
pub fn set_category(conn: &Connection, id: &str, category_id: Option<i64>) -> DbResult<bool> {
    let changed = conn.execute(
        "UPDATE repos SET category_id = ? WHERE id = ?",
        params![category_id, id],
    )?;
    Ok(changed > 0)
}

/// 一批仓库一起改分类，返回真正写了多少行。
///
/// 一条 `UPDATE ... WHERE id IN (...)` 而不是逐个 `set_category`：界面上这是**一次**
/// 操作，几百条逐个写就是几百次提交。调用方负责把它放进事务里。
///
/// id 里有库里没有的（列表上勾完又被别处删了）不算错，它们只是不会被改到——
/// 返回的条数就是真被改到的那些，调用方拿它去说明结果。
pub fn set_category_bulk(
    conn: &Connection,
    ids: &[RepoId],
    category_id: Option<i64>,
) -> DbResult<usize> {
    if ids.is_empty() {
        // `IN ()` 在 sqlite 里是语法错误；而且一条都没勾时本来也没什么好写的。
        return Ok(0);
    }

    let list = vec!["?"; ids.len()].join(",");
    let mut params: Vec<Value> = Vec::with_capacity(ids.len() + 1);
    params.push(match category_id {
        Some(id) => Value::Integer(id),
        None => Value::Null,
    });
    params.extend(ids.iter().map(|id| Value::Text(id.clone())));

    let changed = conn.execute(
        &format!("UPDATE repos SET category_id = ? WHERE id IN ({list})"),
        params_from_iter(params.iter()),
    )?;
    Ok(changed)
}

/// 覆盖仓库的标签集合，顺序由调用方按词表排好。
pub fn set_tags(conn: &Connection, id: &str, tag_ids: &[i64]) -> DbResult<()> {
    conn.execute("DELETE FROM repo_tags WHERE repo_id = ?", [id])?;
    let mut statement = conn.prepare("INSERT INTO repo_tags (repo_id, tag_id) VALUES (?, ?)")?;
    for tag_id in tag_ids {
        statement.execute(params![id, tag_id])?;
    }
    Ok(())
}

/// 用抓回来的元数据补齐字段。**只填空缺**，手工整理过的描述不该被一次刷新冲掉。
///
/// 返回是否真的写进了至少一个字段——调用方用它判断这一轮有没有进展。
pub fn fill_metadata(
    conn: &Connection,
    id: &str,
    description: Option<&str>,
    created_at: Option<i64>,
    stars: Option<u64>,
) -> DbResult<bool> {
    let changed = conn.execute(
        "UPDATE repos SET
             description = CASE
                 WHEN trim(ifnull(description, '')) = '' THEN ?2 ELSE description END,
             created_at  = CASE WHEN created_at IS NULL THEN ?3 ELSE created_at END,
             stars       = CASE WHEN ?4 IS NULL THEN stars ELSE ?4 END
         WHERE id = ?1",
        params![id, description, created_at, stars.map(|stars| stars as i64)],
    )?;
    Ok(changed > 0)
}

/// 仓库是否存在。
pub fn exists(conn: &Connection, id: &str) -> DbResult<bool> {
    let found: Option<i64> = conn
        .query_row("SELECT 1 FROM repos WHERE id = ?", [id], |row| row.get(0))
        .optional()?;
    Ok(found.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::repos::model::CreatedRange;

    fn db() -> Db {
        Db::open_in_memory().unwrap()
    }

    fn repo(name: &str, discovered_at: i64) -> Repo {
        Repo::new(name.to_string(), None, discovered_at)
    }

    fn spec() -> RepoQuerySpec {
        RepoQuerySpec {
            search: None,
            search_scope: Default::default(),
            category: CategoryScope::All,
            search_categories: Vec::new(),
            language: None,
            tags: Vec::new(),
            created: CreatedRange::default(),
            sort: Default::default(),
            direction: RepoSort::default().default_direction(),
            offset: 0,
            limit: 10,
        }
    }

    #[test]
    fn insert_is_idempotent_and_tags_round_trip() {
        let db = db();
        let conn = db.conn();

        conn.execute(
            "INSERT INTO tags (id, name, name_key, position) VALUES (1, 'cli', 'cli', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tags (id, name, name_key, position) VALUES (2, '待读', '待读', 1)",
            [],
        )
        .unwrap();

        let mut first = repo("Coder/Coder", 1);
        first.tags = vec!["cli".to_string(), "待读".to_string()];
        assert!(insert(conn, &first, &[1, 2]).unwrap());
        assert!(
            !insert(conn, &repo("coder/coder", 2), &[]).unwrap(),
            "同名不算新增"
        );

        let all = load_all(conn).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].full_name, "Coder/Coder", "保留首次入库的写法");
        assert_eq!(all[0].tags, ["cli".to_string(), "待读".to_string()]);
    }

    #[test]
    fn page_query_filters_and_counts() {
        let db = db();
        let conn = db.conn();
        for (name, at) in [("a/one", 1), ("b/two", 2), ("c/three", 3)] {
            insert(conn, &repo(name, at), &[]).unwrap();
        }

        let (first, total) = query_page(conn, &RepoQuerySpec { limit: 2, ..spec() }).unwrap();
        assert_eq!(total, 3, "总数是符合条件的全部，不是这一页");
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].full_name, "c/three", "最新的在最前");

        let (second, _) = query_page(
            conn,
            &RepoQuerySpec {
                offset: 2,
                limit: 2,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].full_name, "a/one");
    }

    #[test]
    fn created_filter_covers_open_and_closed_ranges() {
        let db = db();
        let conn = db.conn();
        for (name, created) in [("a/old", 100), ("b/mid", 200), ("c/new", 300)] {
            let mut item = repo(name, 1);
            item.created_at = Some(created);
            insert(conn, &item, &[]).unwrap();
        }
        // 创建时间还没补上的仓库不该落进任何一段。
        insert(conn, &repo("d/unknown", 1), &[]).unwrap();

        let after = |from, to| RepoQuerySpec {
            created: CreatedRange { from, to },
            ..spec()
        };

        let (rows, total) = query_page(conn, &after(Some(200), None)).unwrap();
        assert_eq!(total, 2, "只给起点就是「这个时间之后」");
        assert_eq!(
            rows.iter()
                .map(|row| row.full_name.as_str())
                .collect::<Vec<_>>(),
            ["b/mid", "c/new"]
        );

        let (rows, total) = query_page(conn, &after(Some(150), Some(250))).unwrap();
        assert_eq!(total, 1, "两端都给就是「这段时间之内」");
        assert_eq!(rows[0].full_name, "b/mid");

        let (_, total) = query_page(conn, &after(None, Some(99))).unwrap();
        assert_eq!(total, 0, "只给终点时不会把创建时间未知的也算进来");
    }

    #[test]
    fn search_hits_name_and_reaches_tags() {
        let db = db();
        let conn = db.conn();
        conn.execute(
            "INSERT INTO tags (id, name, name_key, position) VALUES (1, 'cli', 'cli', 0)",
            [],
        )
        .unwrap();

        let mut tagged = repo("coder/coder", 1);
        insert(conn, &tagged, &[]).unwrap();
        tagged = repo("rust-lang/rust", 2);
        insert(conn, &tagged, &[1]).unwrap();

        let (rows, total) = query_page(
            conn,
            &RepoQuerySpec {
                search: Some("%coder%".to_string()),
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(total, 1);
        assert_eq!(rows[0].full_name, "coder/coder");

        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                search: Some("%cli%".to_string()),
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(rows[0].full_name, "rust-lang/rust", "标签也能搜到");
    }

    /// 搜索范围收窄到名称/描述时，其它列（语言、标签、分类）不该再参与命中。
    #[test]
    fn search_scope_narrows_to_the_chosen_columns() {
        let db = db();
        let conn = db.conn();

        insert(conn, &repo("coder/one", 1), &[]).unwrap();
        let mut by_description = repo("a/two", 1);
        by_description.description = Some("a coder tool".to_string());
        insert(conn, &by_description, &[]).unwrap();
        let mut by_language = repo("b/three", 1);
        by_language.language = Some("CoderLang".to_string());
        insert(conn, &by_language, &[]).unwrap();

        let names = |scope: SearchScope| {
            let (rows, _) = query_page(
                conn,
                &RepoQuerySpec {
                    search: Some("%coder%".to_string()),
                    search_scope: scope,
                    ..spec()
                },
            )
            .unwrap();
            let mut names: Vec<String> = rows.into_iter().map(|row| row.full_name).collect();
            names.sort();
            names
        };

        assert_eq!(
            names(SearchScope::All),
            ["a/two", "b/three", "coder/one"],
            "全字段搜：名称、描述、语言都该命中"
        );
        assert_eq!(
            names(SearchScope::Name),
            ["coder/one"],
            "只搜名称时，描述里的词不该命中"
        );
        assert_eq!(
            names(SearchScope::Description),
            ["a/two"],
            "只搜描述时，名称里的词不该命中"
        );
        // 语言在「全部」里，单独搜名称/描述时不该被带进来。
        assert!(
            !names(SearchScope::Name).contains(&"b/three".to_string()),
            "语言列不参与名称搜索"
        );
    }

    /// 单搜分类/标签：只认那一列，而且没命中时必须是空结果，不能退化成「不限」。
    #[test]
    fn search_scope_by_category_and_tag() {
        let db = db();
        let conn = db.conn();
        conn.execute(
            "INSERT INTO categories (id, name, name_key, parent_id, position) \
             VALUES (1, '开发', '开发', NULL, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO categories (id, name, name_key, parent_id, position) \
             VALUES (2, '后端', '后端', 1, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tags (id, name, name_key, position) VALUES (1, 'cli', 'cli', 0)",
            [],
        )
        .unwrap();

        let mut backend = repo("a/one", 1);
        backend.category_id = Some(2);
        insert(conn, &backend, &[]).unwrap();
        insert(conn, &repo("b/two", 1), &[1]).unwrap();
        insert(conn, &repo("c/three", 1), &[]).unwrap();

        let names = |scope: SearchScope, search: &str, categories: Vec<i64>| {
            let (rows, _) = query_page(
                conn,
                &RepoQuerySpec {
                    search: Some(format!("%{search}%")),
                    search_scope: scope,
                    search_categories: categories,
                    ..spec()
                },
            )
            .unwrap();
            let mut names: Vec<String> = rows.into_iter().map(|row| row.full_name).collect();
            names.sort();
            names
        };

        assert_eq!(
            names(SearchScope::Category, "后端", vec![2]),
            ["a/one"],
            "分类命中按 id 集合走，子树里的仓库也算"
        );
        assert_eq!(
            names(SearchScope::Tag, "cli", Vec::new()),
            ["b/two"],
            "标签命中只认标签名"
        );
        assert!(
            names(SearchScope::Category, "不存在的分类", Vec::new()).is_empty(),
            "分类一条都没命中时是空结果，不是「不限」"
        );
        assert!(
            names(SearchScope::Name, "后端", Vec::new()).is_empty(),
            "名称里没有这个词，就不该被带进来"
        );
    }

    /// 三个仓库，语言分别是 Rust / Rust / Go，用来验证语言筛选。
    fn three_languages(conn: &Connection) {
        for (name, language) in [("a/one", "Rust"), ("b/two", "Rust"), ("c/three", "Go")] {
            let mut repo = repo(name, 1);
            repo.language = Some(language.to_string());
            insert(conn, &repo, &[]).unwrap();
        }
    }

    #[test]
    fn language_matches_the_whole_name_and_nothing_else() {
        let db = db();
        let conn = db.conn();
        three_languages(conn);
        // 名字带前缀的那种：筛 Go 不该把 Gosu 也捞进来。
        let mut gosu = repo("d/four", 1);
        gosu.language = Some("Gosu".to_string());
        insert(conn, &gosu, &[]).unwrap();

        let (rows, total) = query_page(
            conn,
            &RepoQuerySpec {
                language: Some("Go".to_string()),
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(total, 1);
        assert_eq!(rows[0].full_name, "c/three");

        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                language: Some("Rust".to_string()),
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn several_tags_must_all_be_present() {
        let db = db();
        let conn = db.conn();
        for (id, name) in [(1, "cli"), (2, "待读")] {
            conn.execute(
                "INSERT INTO tags (id, name, name_key, position) VALUES (?1, ?2, ?2, ?1)",
                params![id, name],
            )
            .unwrap();
        }
        insert(conn, &repo("a/both", 1), &[1, 2]).unwrap();
        insert(conn, &repo("b/only-cli", 2), &[1]).unwrap();
        insert(conn, &repo("c/neither", 3), &[]).unwrap();

        let (rows, total) = query_page(
            conn,
            &RepoQuerySpec {
                tags: vec!["cli".to_string(), "待读".to_string()],
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(total, 1, "两个标签都要有，不是有一个就算");
        assert_eq!(rows[0].full_name, "a/both");

        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                tags: vec!["cli".to_string()],
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn tag_comparison_ignores_case_because_the_key_is_lowercased() {
        let db = db();
        let conn = db.conn();
        conn.execute(
            "INSERT INTO tags (id, name, name_key, position) VALUES (1, 'CLI', 'cli', 0)",
            [],
        )
        .unwrap();
        insert(conn, &repo("a/one", 1), &[1]).unwrap();

        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                tags: vec!["cli".to_string()],
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 1, "词表里存的是 CLI，筛选用小写也得对上");
    }

    #[test]
    fn an_unknown_language_or_tag_matches_nothing_instead_of_everything() {
        // 语言被改名、标签被删掉之后，筛选项就不该悄悄退回「全部」——那会让用户
        // 以为筛选没生效。跟分类那个空子树是同一个道理。
        let db = db();
        let conn = db.conn();
        three_languages(conn);

        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                language: Some("Rustlang".to_string()),
                tags: vec!["没有这个标签".to_string()],
                ..spec()
            },
        )
        .unwrap();
        assert!(rows.is_empty());
    }

    #[test]
    fn an_empty_subtree_scope_matches_nothing() {
        let db = db();
        let conn = db.conn();
        insert(conn, &repo("a/one", 1), &[]).unwrap();

        let (rows, total) = query_page(
            conn,
            &RepoQuerySpec {
                category: CategoryScope::Subtrees(Vec::new()),
                ..spec()
            },
        )
        .unwrap();
        assert!(rows.is_empty());
        assert_eq!(total, 0);
    }

    #[test]
    fn undeleted_category_returns_the_repo_to_uncategorized() {
        let db = db();
        let conn = db.conn();
        conn.execute(
            "INSERT INTO categories (id, parent_id, name, name_key) VALUES (1, NULL, '工具', '工具')",
            [],
        )
        .unwrap();
        let mut one = repo("a/one", 1);
        one.category_id = Some(1);
        insert(conn, &one, &[]).unwrap();
        insert(conn, &repo("b/two", 2), &[]).unwrap();

        assert!(set_category(conn, "a/one", None).unwrap());
        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                category: CategoryScope::Uncategorized,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn metadata_fill_only_touches_missing_fields() {
        let db = db();
        let conn = db.conn();
        let mut one = repo("a/one", 1);
        one.description = Some("原有描述".to_string());
        insert(conn, &one, &[]).unwrap();

        assert!(fill_metadata(conn, "a/one", Some("新描述"), Some(42), Some(7)).unwrap());

        let stored = &load_all(conn).unwrap()[0];
        assert_eq!(
            stored.description.as_deref(),
            Some("原有描述"),
            "不覆盖已有描述"
        );
        assert_eq!(stored.created_at, Some(42));
        assert_eq!(stored.stars, Some(7));
    }

    #[test]
    fn pending_metadata_skips_blank_descriptions() {
        let db = db();
        let conn = db.conn();

        let mut blank = repo("a/one", 1);
        blank.description = Some("   ".to_string());
        insert(conn, &blank, &[]).unwrap();

        let mut done = repo("b/two", 2);
        done.description = Some("有描述".to_string());
        done.created_at = Some(1);
        insert(conn, &done, &[]).unwrap();

        assert_eq!(
            pending_metadata(conn, 10).unwrap(),
            vec!["a/one".to_string()]
        );
        assert_eq!(count_pending_metadata(conn).unwrap(), 1);
    }

    #[test]
    fn deleting_a_repo_takes_its_tag_links() {
        let db = db();
        let conn = db.conn();
        conn.execute(
            "INSERT INTO tags (id, name, name_key, position) VALUES (1, 'cli', 'cli', 0)",
            [],
        )
        .unwrap();
        insert(conn, &repo("a/one", 1), &[1]).unwrap();

        assert!(delete(conn, "a/one").unwrap());
        let links: i64 = conn
            .query_row("SELECT count(*) FROM repo_tags", [], |row| row.get(0))
            .unwrap();
        assert_eq!(links, 0);
        assert!(!exists(conn, "a/one").unwrap());
    }

    #[test]
    fn a_batch_category_write_touches_exactly_the_ids_that_exist() {
        let db = db();
        let conn = db.conn();
        conn.execute(
            "INSERT INTO categories (id, parent_id, name, name_key) VALUES (1, NULL, '工具', '工具')",
            [],
        )
        .unwrap();
        for name in ["a/one", "b/two", "c/three"] {
            insert(conn, &repo(name, 1), &[]).unwrap();
        }

        let picked = vec![
            "a/one".to_string(),
            "b/two".to_string(),
            "查无此repo".to_string(),
        ];
        assert_eq!(
            set_category_bulk(conn, &picked, Some(1)).unwrap(),
            2,
            "只有库里真有的那两条会被改到，条数也照实回报"
        );

        let (rows, total) = query_page(
            conn,
            &RepoQuerySpec {
                category: CategoryScope::Subtrees(vec![1]),
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(total, 2);
        assert_eq!(rows.len(), 2);

        // `None` 是把它们移回未分类，同样是这一批。
        assert_eq!(set_category_bulk(conn, &picked, None).unwrap(), 2);
        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                category: CategoryScope::Uncategorized,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn an_empty_batch_writes_nothing_instead_of_failing() {
        // `IN ()` 在 sqlite 里是语法错误，所以这条得在拼 SQL 之前就拦住。
        let db = db();
        let conn = db.conn();
        assert_eq!(set_category_bulk(conn, &[], Some(1)).unwrap(), 0);
    }

    #[test]
    fn selecting_all_matching_ids_ignores_the_page_window() {
        let db = db();
        let conn = db.conn();
        for (name, language) in [("a/one", "Rust"), ("b/two", "Rust"), ("c/three", "Go")] {
            let mut repo = repo(name, 1);
            repo.language = Some(language.to_string());
            insert(conn, &repo, &[]).unwrap();
        }

        // 一页只装一条，但「全选」要的是整批。
        let ids = ids_matching(
            conn,
            &RepoQuerySpec {
                language: Some("Rust".to_string()),
                offset: 0,
                limit: 1,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(
            ids,
            ["a/one".to_string(), "b/two".to_string()],
            "同语言的都在，顺序跟列表一致（同为发现时间就按名字）"
        );

        let all = ids_matching(conn, &spec()).unwrap();
        assert_eq!(all.len(), 3, "没筛时就是全库");
    }

    // ---- 排序 ----

    /// 造一条带指定语言 / star / 创建时间 / 来源的仓库。
    fn seeded_for_sort(conn: &Connection) {
        // 名字乱序、各维度取值互不相同，方便断言每一种排序的结果。
        let seeds: [(
            &str,
            i64,
            Option<&str>,
            Option<u64>,
            Option<i64>,
            Option<&str>,
        ); 4] = [
            // name, discovered_at, language, stars, created_at, source
            ("b/mid", 2, Some("Go"), Some(50), Some(300), Some("周榜")),
            ("a/one", 1, Some("Rust"), Some(300), Some(100), Some("月榜")),
            ("z/last", 3, Some("C"), Some(5), Some(500), None),
            ("c/plain", 4, None, None, None, Some("手工")),
        ];
        for (name, at, language, stars, created, source) in seeds {
            let mut item = repo(name, at);
            item.language = language.map(str::to_string);
            item.stars = stars;
            item.created_at = created;
            item.source = source.map(str::to_string);
            insert(conn, &item, &[]).unwrap();
        }
    }

    fn names(rows: &[Repo]) -> Vec<&str> {
        rows.iter().map(|r| r.full_name.as_str()).collect()
    }

    #[test]
    fn sorting_by_name_orders_case_and_reverse() {
        let db = db();
        let conn = db.conn();
        seeded_for_sort(conn);

        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                sort: RepoSort::Name,
                direction: SortDirection::Asc,
                limit: 10,
                offset: 0,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(
            names(&rows),
            ["a/one", "b/mid", "c/plain", "z/last"],
            "名字升序"
        );

        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                sort: RepoSort::Name,
                direction: SortDirection::Desc,
                limit: 10,
                offset: 0,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(
            names(&rows),
            ["z/last", "c/plain", "b/mid", "a/one"],
            "名字降序"
        );
    }

    #[test]
    fn sorting_by_stars_keeps_unknown_values_last_in_both_directions() {
        let db = db();
        let conn = db.conn();
        seeded_for_sort(conn);

        // c/plain 没有 star：两个方向都该沉到最后，而不是顶到最前或底。
        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                sort: RepoSort::Stars,
                direction: SortDirection::Desc,
                limit: 10,
                offset: 0,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(
            names(&rows),
            ["a/one", "b/mid", "z/last", "c/plain"],
            "降序 300>50>5，未知 star 排最后"
        );

        // 升序：5 < 50 < 300，未知 c/plain 仍排最后。
        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                sort: RepoSort::Stars,
                direction: SortDirection::Asc,
                limit: 10,
                offset: 0,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(
            names(&rows),
            ["z/last", "b/mid", "a/one", "c/plain"],
            "升序 5<50<300，未知 star 仍排最后"
        );
    }

    #[test]
    fn sorting_by_created_ignores_unknown_rows_in_both_directions() {
        let db = db();
        let conn = db.conn();
        seeded_for_sort(conn);

        // c/plain 没有创建时间：两个方向都该排最后，而不是冒充最老或最新。
        for direction in [SortDirection::Asc, SortDirection::Desc] {
            let (rows, _) = query_page(
                conn,
                &RepoQuerySpec {
                    sort: RepoSort::Created,
                    direction,
                    limit: 10,
                    offset: 0,
                    ..spec()
                },
            )
            .unwrap();
            assert_eq!(
                rows.last().map(|r| r.full_name.as_str()),
                Some("c/plain"),
                "未知创建时间恒排最后（{direction:?}）"
            );
        }

        // 有值的三条在组内随方向翻转：升序 100<300<500。
        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                sort: RepoSort::Created,
                direction: SortDirection::Asc,
                limit: 10,
                offset: 0,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(
            names(&rows),
            ["a/one", "b/mid", "z/last", "c/plain"],
            "创建时间升序 + 未知垫底"
        );
    }

    #[test]
    fn sorting_by_language_and_source_keeps_missing_values_last() {
        let db = db();
        let conn = db.conn();
        seeded_for_sort(conn);

        // 语言升序：C < Go < Rust；c/plain 没有语言，恒排最后（不因方向变）。
        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                sort: RepoSort::Language,
                direction: SortDirection::Asc,
                limit: 10,
                offset: 0,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(
            names(&rows),
            ["z/last", "b/mid", "a/one", "c/plain"],
            "语言升序，未知语言（c/plain）排最后"
        );

        // 来源降序（UTF-8 字节比较）：月榜(E6 9C) > 手工(E6 89) > 周榜(E5 91)，
        // 无来源的 z/last 恒排最后。
        let (rows, _) = query_page(
            conn,
            &RepoQuerySpec {
                sort: RepoSort::Source,
                direction: SortDirection::Desc,
                limit: 10,
                offset: 0,
                ..spec()
            },
        )
        .unwrap();
        assert_eq!(
            names(&rows),
            ["a/one", "c/plain", "b/mid", "z/last"],
            "来源降序，无来源（z/last）排最后"
        );
    }

    #[test]
    fn sorting_by_discovered_keeps_the_default_direction() {
        let db = db();
        let conn = db.conn();
        seeded_for_sort(conn);

        // 默认维度（发现时间）降序：最新的 c/plain (4)、z/last (3) 在前。
        let (rows, _) = query_page(conn, &spec()).unwrap();
        assert_eq!(
            names(&rows),
            ["c/plain", "z/last", "b/mid", "a/one"],
            "默认：发现时间降序"
        );
    }
}

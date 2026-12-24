//! 历史待办清理：删除过去日期里备注为空且未完成的行动。

use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, params};

use crate::model::{ActionId, DomainError};
use crate::store::{OpTrace, Store, encode_date};

/// `settings` 表中记录最近一次执行历史待办清理的日期。
const HISTORY_CLEANUP_ON_KEY: &str = "history_cleanup_on";

impl Store {
    /// 清理今天之前、备注为空且未完成的行动，返回被删除的行动标识。
    ///
    /// 「备注为空」包括 `NULL`、空串与只含空白字符；仍挂着备注媒体的行动视为
    /// 有备注，不参与清理，避免连带丢掉附件。
    ///
    /// # Errors
    ///
    /// 读写失败时返回 [`DomainError::Store`]。
    pub fn cleanup_history_actions(&self, today: NaiveDate) -> Result<Vec<ActionId>, DomainError> {
        let mut trace = OpTrace::begin("cleanup_history_actions");
        let mut connection = self.guard();
        let transaction = connection.transaction()?;
        let deleted = delete_blank_unfinished_history(&transaction, today)?;
        transaction.commit()?;
        trace.ok();
        Ok(deleted)
    }

    /// 每天最多执行一次的历史待办清理。
    ///
    /// 当天已经检查过时直接返回空列表；否则在同一事务里删除符合条件的行动并记下
    /// 当天日期。失败时整体回滚，下一次仍会重试。
    ///
    /// # Errors
    ///
    /// 读写失败时返回 [`DomainError::Store`]。
    pub fn cleanup_history_actions_daily(
        &self,
        today: NaiveDate,
    ) -> Result<Vec<ActionId>, DomainError> {
        let mut trace = OpTrace::begin("cleanup_history_actions_daily");
        let mut connection = self.guard();
        let transaction = connection.transaction()?;
        let today_raw = encode_date(today);
        let last: Option<String> = transaction
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![HISTORY_CLEANUP_ON_KEY],
                |row| row.get(0),
            )
            .optional()?;
        if last.as_deref() == Some(today_raw.as_str()) {
            trace.ok();
            return Ok(Vec::new());
        }
        let deleted = delete_blank_unfinished_history(&transaction, today)?;
        transaction.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![HISTORY_CLEANUP_ON_KEY, today_raw],
        )?;
        transaction.commit()?;
        trace.ok();
        Ok(deleted)
    }
}

fn delete_blank_unfinished_history(
    connection: &Connection,
    today: NaiveDate,
) -> Result<Vec<ActionId>, DomainError> {
    let mut statement = connection.prepare(
        "SELECT a.id, a.note
           FROM actions a
          WHERE a.on_date < ?1
            AND a.status <> 'done'
            AND NOT EXISTS (
                SELECT 1 FROM action_media m WHERE m.action_id = a.id
            )
          ORDER BY a.id",
    )?;
    let rows = statement.query_map(params![encode_date(today)], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?))
    })?;
    let mut ids = Vec::new();
    for row in rows {
        let (id, note) = row?;
        if note.as_deref().is_none_or(|text| text.trim().is_empty()) {
            ids.push(id);
        }
    }
    drop(statement);
    for id in &ids {
        connection.execute("DELETE FROM actions WHERE id = ?1", params![id])?;
    }
    Ok(ids.into_iter().map(ActionId).collect())
}

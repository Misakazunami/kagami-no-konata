-- 工作区 id 退役记录
--
-- 工作区被移除后，它的 id 不能再次分配给新目录：旧会话/旧快照可能在别处
-- 还引用着这个 id，复用会让旧引用悄悄指向完全不同的目录。这里持久保存
-- 退役过的 id，`derive_root_id` 与清理逻辑都以此为准。
CREATE TABLE IF NOT EXISTS workspace_tombstones (
    id          TEXT PRIMARY KEY,
    retired_at  TEXT NOT NULL
);

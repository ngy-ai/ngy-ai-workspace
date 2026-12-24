//! 收藏仓库的数据模型，以及列表查询的条件与结果形状。

/// 仓库的稳定身份：`owner/repo` 的小写形式。
///
/// 排序、去重、编辑都作用在它上面；展示时才回到 `Repo::full_name` 的原始大小写。
/// 库里它就是主键。
pub type RepoId = String;

/// 列表默认一页装多少个。
pub const DEFAULT_PAGE_SIZE: usize = 50;

/// 一个被管理的仓库。
///
/// 这对应 `repos` 表的一行。分类用 `category_id` 引用分类树上的一个节点而不是
/// 存名字：改分类名或挪走整棵子树时，仓库这一行完全不用动。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    /// `owner/repo`，保留 GitHub 上的原始大小写。
    pub full_name: String,
    /// 仓库地址，例如 `https://github.com/coder/coder`。
    pub url: String,
    /// About 的原文，来自仓库页面。
    pub description: Option<String>,
    /// 人工填写的汉语描述。留空表示尚未填写。
    pub description_zh: Option<String>,
    /// 发现时间（即入库时间），Unix 秒。
    pub discovered_at: i64,
    /// 仓库创建时间，Unix 秒。需要 GitHub 接口，可能暂时为空。
    pub created_at: Option<i64>,
    /// 发现来源的名称；手工添加时为 `None`。
    pub source: Option<String>,
    pub language: Option<String>,
    pub stars: Option<u64>,
    /// 所属分类在树上的节点 id。`None` 表示未分类。
    pub category_id: Option<i64>,
    /// 标签名字，顺序由词表决定。
    pub tags: Vec<String>,
}

impl Repo {
    /// 手工添加时使用：描述与创建时间留空，等元数据补全步骤去填。
    pub fn new(full_name: String, source: Option<String>, discovered_at: i64) -> Self {
        Self {
            url: format!("https://github.com/{full_name}"),
            full_name,
            description: None,
            description_zh: None,
            discovered_at,
            created_at: None,
            source,
            language: None,
            stars: None,
            category_id: None,
            tags: Vec::new(),
        }
    }

    pub fn id(&self) -> RepoId {
        self.full_name.to_lowercase()
    }

    /// 列表里显示的一行描述：汉语优先，其次原文。
    pub fn display_description(&self) -> Option<&str> {
        clean_text(self.description_zh.as_deref())
            .or_else(|| clean_text(self.description.as_deref()))
    }

    /// 还有字段没取到，需要再次访问 GitHub。
    pub fn has_pending_metadata(&self) -> bool {
        clean_text(self.description.as_deref()).is_none() || self.created_at.is_none()
    }
}

/// 列表里渲染一行所需的全部东西。是 `Repo` 的展示快照，不持有领域对象。
///
/// 分类在这里已经是可读的路径而不是 id——列表离数据库最远，不该知道 id 的存在。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoRow {
    pub id: RepoId,
    pub full_name: String,
    pub subtitle: String,
    pub language: Option<String>,
    pub pending_metadata: bool,
    /// 完整路径，例如 `开发/前端`。
    pub category_path: Option<String>,
    /// 列表行很窄，色块只画末级名字。
    pub category_leaf: Option<String>,
    pub tags: Vec<String>,
}

/// 列表上方的分类筛选。
///
/// 「未分类」是一个独立的选项而不是「名字为空」：没归类的仓库是真实存在的一类，
/// 得能单独看它们。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CategoryFilter {
    #[default]
    All,
    Uncategorized,
    /// 按完整路径筛选，选中上级等于选中它整棵子树。
    Named(String),
}

/// 分类筛选落到 SQL 上的形状：路径已经在内存里解析成了节点 id。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CategoryScope {
    All,
    Uncategorized,
    /// 选中的那棵子树里的全部节点 id（含选中节点自己）。
    Subtrees(Vec<i64>),
}

/// 按仓库创建时间筛选。两端都是 Unix 秒、闭区间；`None` 表示那一端不限。
///
/// 两端都能空：只填起点是「某个时间之后创建的」，只填终点是「某个时间之前
/// 创建的」，两端都填就是「某段时间之内」。还没补到创建时间的仓库不落在任何
/// 区间里——筛选时被当作「不在范围内」。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CreatedRange {
    pub from: Option<i64>,
    pub to: Option<i64>,
}

impl CreatedRange {
    pub fn is_empty(&self) -> bool {
        self.from.is_none() && self.to.is_none()
    }
}

/// 列表的排序维度。
///
/// 它回答的是「同一批仓库摆成什么顺序」，跟筛选（谁留在结果里）是两件事：
/// 切排序不会让条数变，清筛选也不会把排序带回去。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RepoSort {
    /// 发现时间（入库时间）。默认维度——刚发现/刚加进来的排前面。
    #[default]
    Discovered,
    /// 仓库名。
    Name,
    /// 语言。
    Language,
    /// Star 数。
    Stars,
    /// 仓库在 GitHub 上的创建时间。
    Created,
    /// 发现来源。
    Source,
}

impl RepoSort {
    /// 每个维度最自然的方向：名字/语言/来源升序，星数/时间降序。
    ///
    /// 用户改完方向可以手动来回切；换一个维度的时候回到这里的默认，
    /// 省得「上一个维度的方向」被带到新维度上。
    pub fn default_direction(self) -> SortDirection {
        match self {
            Self::Name | Self::Language | Self::Source => SortDirection::Asc,
            Self::Discovered | Self::Created | Self::Stars => SortDirection::Desc,
        }
    }

    /// 维度在界面上的名字。
    pub fn label(self) -> &'static str {
        match self {
            Self::Discovered => "发现时间",
            Self::Name => "名称",
            Self::Language => "语言",
            Self::Stars => "Star",
            Self::Created => "创建时间",
            Self::Source => "来源",
        }
    }

    /// 维度的稳定 key，交给下拉用（不是下标，增删选项也不会错位）。
    pub fn key(self) -> &'static str {
        match self {
            Self::Discovered => "discovered",
            Self::Name => "name",
            Self::Language => "language",
            Self::Stars => "stars",
            Self::Created => "created",
            Self::Source => "source",
        }
    }

    /// 下拉交回的 key 换回维度。认不出的退回默认（发现时间）。
    pub fn from_key(key: &str) -> Self {
        match key {
            "name" => Self::Name,
            "language" => Self::Language,
            "stars" => Self::Stars,
            "created" => Self::Created,
            "source" => Self::Source,
            _ => Self::Discovered,
        }
    }
}

/// 排序方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SortDirection {
    #[default]
    Asc,
    Desc,
}

impl SortDirection {
    pub fn opposite(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }
}

/// 搜索落在哪一列上。
///
/// 默认 [`SearchScope::All`]：名称、描述、语言、分类、标签一起搜。选中某一项就
/// 只搜那一列——比如只想按描述里的词找，就不用被名称里的同名片段干扰。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchScope {
    #[default]
    All,
    /// 仓库全名（`owner/name`）。
    Name,
    /// 描述（原文与汉语描述）。
    Description,
    /// 分类名。命中一个节点等于命中它整棵子树。
    Category,
    /// 标签名。
    Tag,
}

impl SearchScope {
    /// 固定顺序，界面上的选项照着它摆。
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Name,
        Self::Description,
        Self::Category,
        Self::Tag,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Name => "名称",
            Self::Description => "描述",
            Self::Category => "分类",
            Self::Tag => "标签",
        }
    }

    /// 界面上记选项的键。只在本界面的下拉里用，不进库。
    pub fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Name => "name",
            Self::Description => "description",
            Self::Category => "category",
            Self::Tag => "tag",
        }
    }

    pub fn from_key(key: &str) -> Self {
        Self::ALL
            .iter()
            .copied()
            .find(|scope| scope.key() == key)
            .unwrap_or_default()
    }

    /// 分类名参与搜索的两种范围：全字段、以及单搜分类。
    pub fn searches_categories(self) -> bool {
        matches!(self, Self::All | Self::Category)
    }

    /// 搜索框的提示语跟着范围走，否则用户不知道现在只搜哪一列。
    ///
    /// 「全部」那一句原先把五个字段名都写上，窄面板里必被裁掉后半截，看着像坏了；
    /// 范围本来就写在下拉按钮上，提示语只要说清「在这儿打字就是搜仓库」。
    pub fn placeholder(self) -> &'static str {
        match self {
            Self::All => "搜索仓库",
            Self::Name => "搜索名称",
            Self::Description => "搜索描述",
            Self::Category => "搜索分类",
            Self::Tag => "搜索标签",
        }
    }
}

/// 一次列表查询的条件。
///
/// 各个维度之间是**且**的关系：分类、语言、标签、创建时间各自筛一遍，
/// 谁都满足才留下。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoQuery {
    pub search: String,
    /// 搜索落在哪一列。默认全字段。
    pub search_scope: SearchScope,
    pub category: CategoryFilter,
    /// 按编程语言精确筛选。`None` 是「不限语言」——注意它跟「没有语言」不是
    /// 一回事：后者是还没补元数据的仓库，不该被当成一种语言来选。
    pub language: Option<String>,
    /// 要**同时**具备的标签名。空就是不限。
    ///
    /// 按词表顺序存而不是按点击先后：同样的选择集合必须写出同样的条件，
    /// 否则「条件没变就不重查」这类比较会因为点单顺序不同而失效。
    pub tags: Vec<String>,
    /// 按仓库创建时间筛选。两端都空就是不限。
    pub created: CreatedRange,
    /// 摆成什么顺序。方向单独记：同维度的升/降序是用户的选择，不该被维度
    /// 自带的「默认方向」覆盖掉。
    pub sort: RepoSort,
    pub direction: SortDirection,
    /// 从 0 开始的页码。
    pub page: usize,
    pub page_size: usize,
}

impl Default for RepoQuery {
    fn default() -> Self {
        Self {
            search: String::new(),
            search_scope: SearchScope::default(),
            category: CategoryFilter::All,
            language: None,
            tags: Vec::new(),
            created: CreatedRange::default(),
            sort: RepoSort::default(),
            direction: RepoSort::default().default_direction(),
            page: 0,
            page_size: DEFAULT_PAGE_SIZE,
        }
    }
}

impl RepoQuery {
    /// 任何一个维度上加了条件。
    ///
    /// 「一个都没筛」与「筛完什么都不剩」要说不同的话，靠它来分。
    pub fn has_filters(&self) -> bool {
        !self.search.trim().is_empty()
            || self.category != CategoryFilter::All
            || self.language.is_some()
            || !self.tags.is_empty()
            || !self.created.is_empty()
    }
}

/// 已经解析好、可以直接拼进 SQL 的条件。
pub struct RepoQuerySpec {
    /// 小写并转义过的 `LIKE` 模式；`None` 表示不搜。
    pub search: Option<String>,
    /// 搜索限定的那一列。`All` 表示全字段（含语言、分类、标签）。
    pub search_scope: SearchScope,
    pub category: CategoryScope,
    /// 搜索词命中的分类节点（含它们的后代）。搜索时用得上。
    pub search_categories: Vec<i64>,
    /// 语言的原始写法。`repos.language` 存的就是 GitHub 给的那个字符串，
    /// 不做大小写归一——`Rust` 和 `rust` 在 GitHub 上是同一个，但库里只有一种写法。
    pub language: Option<String>,
    /// 标签的 [`name_key`](crate::taxonomy::model::name_key)（小写）。比较走它，
    /// 词表里存的是第一次出现的写法。
    pub tags: Vec<String>,
    /// 创建时间的闭区间，`None` 那一端不限。
    pub created: CreatedRange,
    /// 主排序维度与方向。`r.id`（lowercase）作 tiebreaker，保证全序稳定。
    pub sort: RepoSort,
    pub direction: SortDirection,
    pub offset: usize,
    pub limit: usize,
}

/// 一页查询结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoPage {
    pub rows: Vec<RepoRow>,
    /// 符合条件的总数，不是这一页的条数。
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
}

impl RepoPage {
    /// 总页数。一条都没有时也算一页——界面照样要显示「第 1/1 页」而不是「第 1/0 页」。
    pub fn page_count(&self) -> usize {
        if self.page_size == 0 {
            return 1;
        }
        self.total.div_ceil(self.page_size).max(1)
    }

    /// 页码是否已经越界（比如筛完之后停在了后面几页）。
    pub fn is_out_of_range(&self) -> bool {
        self.page >= self.page_count()
    }

    pub fn has_prev(&self) -> bool {
        self.page > 0
    }

    pub fn has_next(&self) -> bool {
        self.page + 1 < self.page_count()
    }

    /// 这一页第一条在全体里的序号，从 1 开始；空页为 0。
    pub fn first_index(&self) -> usize {
        if self.rows.is_empty() {
            0
        } else {
            self.page * self.page_size + 1
        }
    }

    pub fn last_index(&self) -> usize {
        if self.rows.is_empty() {
            0
        } else {
            self.page * self.page_size + self.rows.len()
        }
    }
}

/// 把 `owner/repo`、`https://github.com/owner/repo`、`github.com/owner/repo.git`
/// 之类的输入统一成 `owner/repo`。
pub fn parse_full_name(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let path = without_scheme
        .strip_prefix("github.com/")
        .unwrap_or(without_scheme);

    let mut parts = path.trim_matches('/').split('/');
    let owner = parts.next()?;
    let name = parts.next()?;
    if parts.next().is_some() {
        // 多出来的段（/tree/main 之类）不算仓库标识。
        return None;
    }

    let name = name.strip_suffix(".git").unwrap_or(name);
    if !is_repo_segment(owner) || !is_repo_segment(name) {
        return None;
    }
    Some(format!("{owner}/{name}"))
}

fn is_repo_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// 人工输入里常见全角空格与多余换行，统一收干净。
fn clean_text(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_forms_people_actually_paste() {
        for input in [
            "coder/coder",
            "  coder/coder  ",
            "https://github.com/coder/coder",
            "http://github.com/coder/coder/",
            "github.com/coder/coder",
            "https://github.com/coder/coder.git",
        ] {
            assert_eq!(
                parse_full_name(input).as_deref(),
                Some("coder/coder"),
                "输入：{input}"
            );
        }
    }

    #[test]
    fn rejects_input_that_is_not_a_repository() {
        for input in [
            "",
            "coder",
            "coder/coder/tree/main",
            "https://gitlab.com/coder/coder",
            "https://github.com/",
        ] {
            assert_eq!(parse_full_name(input), None, "输入：{input}");
        }
    }

    #[test]
    fn id_is_case_insensitive_so_the_same_repo_never_lands_twice() {
        let upper = Repo::new("Coder/Coder".to_string(), None, 0);
        let lower = Repo::new("coder/coder".to_string(), None, 0);
        assert_eq!(upper.id(), lower.id());
    }

    #[test]
    fn a_fresh_repo_has_no_category_and_no_tags() {
        let repo = Repo::new("coder/coder".to_string(), None, 1);
        assert_eq!(repo.category_id, None);
        assert!(repo.tags.is_empty());
        assert_eq!(repo.url, "https://github.com/coder/coder");
    }

    #[test]
    fn display_description_prefers_the_manual_chinese_text() {
        let mut repo = Repo::new("coder/coder".to_string(), None, 0);
        assert_eq!(repo.display_description(), None);

        repo.description = Some("原文".into());
        assert_eq!(repo.display_description(), Some("原文"));

        repo.description_zh = Some("  汉语  ".into());
        assert_eq!(repo.display_description(), Some("汉语"));

        // 只有空白的手工描述等同于没填。
        repo.description_zh = Some("   ".into());
        assert_eq!(repo.display_description(), Some("原文"));
    }

    #[test]
    fn pending_metadata_tracks_both_missing_fields() {
        let mut repo = Repo::new("coder/coder".to_string(), None, 0);
        assert!(repo.has_pending_metadata());

        repo.description = Some("描述".into());
        assert!(repo.has_pending_metadata(), "创建时间仍然缺失");

        repo.created_at = Some(1);
        assert!(!repo.has_pending_metadata());
    }

    /// 造一页结果：只关心条数，行内容无所谓。
    fn page(total: usize, page: usize, rows: usize) -> RepoPage {
        RepoPage {
            rows: (0..rows)
                .map(|index| RepoRow {
                    id: format!("a/{index}"),
                    full_name: format!("a/{index}"),
                    subtitle: String::new(),
                    language: None,
                    pending_metadata: false,
                    category_path: None,
                    category_leaf: None,
                    tags: Vec::new(),
                })
                .collect(),
            total,
            page,
            page_size: 50,
        }
    }

    #[test]
    fn page_count_never_drops_to_zero() {
        assert_eq!(page(0, 0, 0).page_count(), 1, "空库也要显示第 1/1 页");
        assert_eq!(page(50, 0, 50).page_count(), 1);
        assert_eq!(page(51, 0, 50).page_count(), 2);
        assert_eq!(page(120, 1, 50).page_count(), 3);
    }

    #[test]
    fn the_last_page_may_be_partial() {
        let last = page(120, 2, 20);
        assert_eq!(last.first_index(), 101);
        assert_eq!(last.last_index(), 120);
        assert!(last.has_prev());
        assert!(!last.has_next());

        let first = page(120, 0, 50);
        assert_eq!(first.first_index(), 1);
        assert_eq!(first.last_index(), 50);
        assert!(!first.has_prev());
        assert!(first.has_next());

        let empty = page(120, 3, 0);
        assert_eq!(empty.first_index(), 0);
        assert!(empty.is_out_of_range(), "筛完之后页码可能落在范围外");
    }
}

//! 全局跨模块搜索索引：页面 / 参数分组条目，支持中文 / 英文 / CLI flag 匹配，
//! 点击后跳转到页面与卡片锚点，并在参数页高亮匹配的参数行。

use crate::caldera::params::{Group, ParamSpec, GROUPS, SPECS};
use crate::i18n::Language;
use crate::ui::workbench::NavPage;

#[derive(Clone, Debug)]
pub struct SearchEntry {
    pub title: String,
    pub module_sub: String,
    pub page: NavPage,
    /// 目标页面卡片（section）索引，与 NavPage::anchors 对应
    pub section_idx: usize,
    /// 点击后写入 search_query 的字符串；非空时参数页据此高亮匹配项
    pub highlight_query: String,
}

const ALL_PAGES: [NavPage; 11] = [
    NavPage::Launch,
    NavPage::Server,
    NavPage::Model,
    NavPage::Params,
    NavPage::Presets,
    NavPage::Logs,
    NavPage::Command,
    NavPage::Build,
    NavPage::BuildLogs,
    NavPage::Mcp,
    NavPage::Settings,
];

fn group_specs(group: Group) -> Vec<&'static ParamSpec> {
    SPECS.iter().filter(|s| s.group == group).collect()
}

/// 分组条目里匹配到的最佳高亮 query：
/// 先按参数 id / 标签 / 描述找到具体参数，回退到用户原始查询。
fn pick_highlight_query(specs: &[&ParamSpec], query: &str) -> String {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return String::new();
    }
    let qbare = q.trim_start_matches('-');
    specs
        .iter()
        .find(|s| {
            let id = s.id.to_lowercase();
            (!qbare.is_empty() && id.contains(qbare))
                || s.zh.to_lowercase().contains(&q)
                || s.en.to_lowercase().contains(&q)
                || s.desc_zh.to_lowercase().contains(&q)
                || s.desc_en.to_lowercase().contains(&q)
        })
        .map(|s| format!("--{}", s.id))
        .unwrap_or_else(|| query.trim().to_string())
}

pub fn all_entries(lang: &Language) -> Vec<SearchEntry> {
    let zh = matches!(lang, Language::Zh);
    let mut out = Vec::with_capacity(ALL_PAGES.len() + GROUPS.len() + 1);

    // ── 页面条目 ──
    for p in ALL_PAGES {
        let (title, sub) = p.search_entry(zh);
        out.push(SearchEntry {
            title: title.to_string(),
            module_sub: sub.to_string(),
            page: p,
            section_idx: 0,
            highlight_query: String::new(),
        });
    }

    // ── 参数分组条目（与参数页卡片一一对应：概览在 0，分组从 1 开始）──
    for (gi, &group) in GROUPS.iter().enumerate() {
        let specs = group_specs(group);
        if specs.is_empty() {
            continue;
        }
        let gtitle = group.title(zh);
        let sample: Vec<String> = specs.iter().take(3).map(|s| format!("--{}", s.id)).collect();
        let title = format!("{} · {}", gtitle, sample.join(" / "));
        let module_sub = if zh {
            format!("参数 · {}", gtitle)
        } else {
            format!("Params · {}", gtitle)
        };
        out.push(SearchEntry {
            title,
            module_sub,
            page: NavPage::Params,
            section_idx: gi + 1,
            highlight_query: pick_highlight_query(&specs, ""),
        });
    }

    // ── 高级：自由参数 ──
    out.push(SearchEntry {
        title: if zh {
            "高级：自由参数 · 任意 --flag 逐行指定".to_string()
        } else {
            "Advanced: free-form arguments · any --flag per line".to_string()
        },
        module_sub: if zh {
            "参数 · 高级".to_string()
        } else {
            "Params · Advanced".to_string()
        },
        page: NavPage::Params,
        section_idx: GROUPS.len() + 1,
        highlight_query: String::new(),
    });

    out
}

fn entry_keywords(entry: &SearchEntry, lang: &Language) -> String {
    let zh = matches!(lang, Language::Zh);
    if entry.page == NavPage::Params && entry.section_idx >= 1 && entry.section_idx <= GROUPS.len()
    {
        let group = GROUPS[entry.section_idx - 1];
        let specs = group_specs(group);
        let mut kw = format!(
            "{} {} 参数参数 params --flag",
            group.title(true),
            group.title(false)
        );
        for s in specs {
            kw.push_str(&format!(
                " --{} {} {} {} {}",
                s.id, s.zh, s.en, s.desc_zh, s.desc_en
            ));
        }
        kw
    } else if entry.page == NavPage::Params && entry.section_idx == GROUPS.len() + 1 {
        "advanced extra free args flag 自由参数 高级 任意 逐行 --diag-dump".to_string()
    } else {
        let (title, sub) = entry.page.search_entry(zh);
        format!(
            "{} {} {} {} {}",
            title,
            sub,
            entry.page.module_title(zh),
            entry.page.module_title(!zh),
            entry.page.sidebar_label(zh),
        )
    }
}

pub fn search(lang: &Language, query: &str) -> Vec<SearchEntry> {
    let q = query.trim().to_lowercase();
    let mut entries = all_entries(lang);
    if !q.is_empty() {
        entries.retain(|e| {
            e.title.to_lowercase().contains(&q)
                || e.module_sub.to_lowercase().contains(&q)
                || entry_keywords(e, lang).to_lowercase().contains(&q)
        });
        // 参数分组条目：根据查询挑选最贴切的高亮参数
        for e in entries.iter_mut() {
            if e.page == NavPage::Params && e.section_idx >= 1 && e.section_idx <= GROUPS.len() {
                let specs = group_specs(GROUPS[e.section_idx - 1]);
                e.highlight_query = pick_highlight_query(&specs, query);
            }
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_param_flag_and_targets_group_card() {
        let res = search(&Language::Zh, "--kv-resident");
        let hit = res
            .iter()
            .find(|e| e.page == NavPage::Params && e.section_idx == 1)
            .expect("should hit Context & KV group");
        assert_eq!(hit.highlight_query, "--kv-resident");
    }

    #[test]
    fn search_matches_chinese_group_title() {
        let res = search(&Language::Zh, "投机解码");
        assert!(res
            .iter()
            .any(|e| e.page == NavPage::Params && e.section_idx == 5));
    }

    #[test]
    fn params_anchors_match_group_cards() {
        let zh = NavPage::Params.anchors(true);
        assert_eq!(zh.len(), GROUPS.len() + 2);
        assert_eq!(zh[0], "参数概览");
        assert_eq!(zh[1], GROUPS[0].title(true));
        assert_eq!(zh[zh.len() - 1], "自由参数");
        let en = NavPage::Params.anchors(false);
        assert_eq!(en.len(), GROUPS.len() + 2);
    }

    #[test]
    fn empty_query_lists_pages_groups_and_extra() {
        let res = search(&Language::Zh, "");
        assert!(res.iter().any(|e| e.page == NavPage::Launch));
        assert_eq!(
            res.iter()
                .filter(|e| e.page == NavPage::Params && e.section_idx >= 1)
                .count(),
            GROUPS.len() + 1
        );
    }
}

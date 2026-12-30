//! Shared stash loading, semantic export and session views.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use super::{
    AdvancedStashSlotView, ChronicleSummaryView, ContainerKind, EditorSession, SharedStashTabView,
    SharedStashView, build_item_card, container_kind_for_shared_page, encode_shared_stash_item_index,
    resolve_item_image_url, resolve_item_image_url_by_code, standard_shared_stash_filename,
};
use crate::domain::stash::SharedStash;
use crate::item::HuffmanTree;

impl EditorSession {
    /// Returns the disk path of the loaded `.d2i` shared stash if loaded from disk.
    pub fn shared_stash_source_path(&self) -> Option<&str> {
        self.shared_stash_path.as_deref()
    }

    /// Marks the currently loaded shared stash as saved and optionally updates its disk path/label.
    pub fn mark_shared_stash_saved(&mut self, saved_path: Option<String>) {
        self.shared_stash_dirty = false;
        if let Some(path) = saved_path.filter(|p| !p.trim().is_empty()) {
            if let Some(name) = Path::new(&path).file_name().and_then(|n| n.to_str()) {
                self.shared_stash_label = Some(name.to_string());
            }
            self.shared_stash_path = Some(path);
        }
        self.revision += 1;
    }

    /// Loads a `.d2i` shared stash buffer into this session without disturbing the `.d2s` save.
    pub fn load_shared_stash_bytes(
        &mut self,
        bytes: &[u8],
        label: impl Into<String>,
        source_path: Option<String>,
    ) -> Result<(), String> {
        let huffman = HuffmanTree::new();
        let stash = SharedStash::from_bytes(bytes, &huffman)
            .map_err(|e| format!("Failed to parse shared stash: {}", e.error))?;
        self.shared_stash = Some(Arc::new(stash));
        self.shared_stash_label = Some(label.into());
        self.shared_stash_path = source_path;
        self.shared_stash_dirty = false;
        self.revision += 1;
        Ok(())
    }

    /// Serializes the loaded shared stash via cache-free semantic reconstruction.
    pub fn to_shared_stash_bytes(&self) -> Result<Vec<u8>, String> {
        let stash = self
            .shared_stash
            .as_ref()
            .ok_or_else(|| "No shared stash is currently loaded.".to_string())?;
        let huffman = HuffmanTree::new();
        stash.to_bytes_semantic(&huffman)
    }

    pub(super) fn project_shared_stash(&self) -> Option<SharedStashView> {
        let stash = self.shared_stash.as_ref()?;
        let source_label = self
            .shared_stash_label
            .clone()
            .unwrap_or_else(|| "shared_stash.d2i".to_string());
        let (is_standard_location, non_standard_warning) = evaluate_shared_stash_standard_status(
            self.save_source_path.as_deref(),
            self.shared_stash_path.as_deref(),
            &source_label,
            self.is_hardcore,
        );

        let mut normal_tabs = Vec::new();
        let mut present_advanced: HashMap<String, (i32, Option<String>)> = HashMap::new();
        let mut chronicle_summary = None;

        for (page_idx, page) in stash.pages.iter().enumerate() {
            match page.header.page_type {
                crate::domain::stash::SharedStashPageType::Normal => {
                    let tab_num = normal_tabs.len() + 1;
                    let items = match &page.body {
                        crate::domain::stash::SharedStashPageBody::Items { items, .. } => items
                            .iter()
                            .enumerate()
                            .map(|(item_idx, item)| {
                                build_item_card(
                                    encode_shared_stash_item_index(page_idx, item_idx),
                                    item,
                                    self.char_level,
                                    &[],
                                    container_kind_for_shared_page(page_idx)
                                        .unwrap_or(ContainerKind::Stash),
                                    None,
                                    i32::from(item.header.x),
                                    i32::from(item.header.y),
                                )
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    normal_tabs.push(SharedStashTabView {
                        page_index: page_idx as i32,
                        label: format!("Shared {tab_num}"),
                        gold: i32::try_from(page.header.gold).unwrap_or(i32::MAX),
                        items,
                    });
                }
                crate::domain::stash::SharedStashPageType::Advanced => {
                    if let crate::domain::stash::SharedStashPageBody::Items { items, .. } =
                        &page.body
                    {
                        for item in items {
                            let code = item.code.trim().to_string();
                            let quantity = item
                                .body
                                .d2r_v3_auxiliary
                                .as_ref()
                                .and_then(|a| a.advanced_stash_quantity)
                                .map(i32::from)
                                .unwrap_or(0);
                            present_advanced.insert(code, (quantity, resolve_item_image_url(item)));
                        }
                    }
                }
                crate::domain::stash::SharedStashPageType::Special => {
                    if let crate::domain::stash::SharedStashPageBody::Chronicle(chronicle) =
                        &page.body
                    {
                        chronicle_summary = Some(ChronicleSummaryView {
                            set_count: i32::from(chronicle.category_counts[0]),
                            unique_count: i32::from(chronicle.category_counts[1]),
                            runeword_count: i32::from(chronicle.category_counts[2]),
                            total_records: chronicle.records.len() as i32,
                        });
                    }
                }
                crate::domain::stash::SharedStashPageType::Unknown(_) => {}
            }
        }

        // Emit all 91 canonical Advanced Stash slots from d2r-data SSoT.
        let mut advanced_slots = Vec::new();
        let mut matched_codes = BTreeSet::new();
        for spec in crate::data::advanced_stash::ADVANCED_STASH_SLOTS {
            let template = crate::data::DataRepository::get_item_template(spec.code);
            let name = template
                .map(|t| t.name.to_string())
                .unwrap_or_else(|| spec.code.to_string());
            let (present, quantity, image_url) = match present_advanced.get(spec.code) {
                Some((qty, img)) => {
                    matched_codes.insert(spec.code.to_string());
                    (
                        true,
                        *qty,
                        img.clone().or_else(|| resolve_item_image_url_by_code(spec.code)),
                    )
                }
                None => (false, 0, resolve_item_image_url_by_code(spec.code)),
            };
            advanced_slots.push(AdvancedStashSlotView {
                code: spec.code.to_string(),
                name,
                category: spec.category.to_string(),
                group: spec.group.to_string(),
                col: i32::from(spec.col),
                row: i32::from(spec.row),
                height: i32::from(spec.height),
                present,
                quantity,
                image_url,
            });
        }
        // Preserve any extra non-canonical items so nothing in page_type=1 is hidden.
        for (code, (qty, img)) in present_advanced {
            if !matched_codes.contains(&code) {
                let template = crate::data::DataRepository::get_item_template(&code);
                let category = classify_advanced_stash_category(
                    template.and_then(|t| t.item_type),
                );
                let name = template
                    .map(|t| t.name.to_string())
                    .unwrap_or_else(|| code.clone());
                advanced_slots.push(AdvancedStashSlotView {
                    code,
                    name,
                    category: category.to_string(),
                    group: "extra".to_string(),
                    col: 0,
                    row: 0,
                    height: 1,
                    present: true,
                    quantity: qty,
                    image_url: img,
                });
            }
        }

        Some(SharedStashView {
            source_label,
            source_path: self.shared_stash_path.clone(),
            is_standard_location,
            non_standard_warning,
            dirty: self.shared_stash_dirty,
            total_gold: i32::try_from(stash.total_gold()).unwrap_or(i32::MAX),
            normal_tabs,
            advanced_slots,
            chronicle_summary,
        })
    }
}

fn classify_advanced_stash_category(item_type: Option<&str>) -> &'static str {
    match item_type {
        Some("rune") => "runes",
        Some(t) if t.starts_with("gem") => "gems",
        _ => "materials",
    }
}

fn evaluate_shared_stash_standard_status(
    save_path: Option<&str>,
    stash_path: Option<&str>,
    stash_label: &str,
    is_hardcore: bool,
) -> (bool, Option<String>) {
    let expected_name = standard_shared_stash_filename(is_hardcore);
    let actual_name = stash_path
        .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
        .unwrap_or(stash_label);
    let name_matches = actual_name.eq_ignore_ascii_case(expected_name);

    let dir_matches = match (save_path, stash_path) {
        (Some(sp), Some(dp)) => {
            let sp_dir = Path::new(sp).parent();
            let dp_dir = Path::new(dp).parent();
            match (sp_dir, dp_dir) {
                (Some(a), Some(b)) => {
                    let ca = std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
                    let cb = std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
                    ca == cb
                }
                _ => false,
            }
        }
        (None, _) => name_matches,
        (Some(_), None) => false,
    };

    if name_matches && dir_matches {
        (true, None)
    } else {
        let mode_label = if is_hardcore { "Hardcore" } else { "Softcore" };
        (
            false,
            Some(format!(
                "Non-standard shared stash ({actual_name}): expected {mode_label} standard '{expected_name}' in the active save folder."
            )),
        )
    }
}

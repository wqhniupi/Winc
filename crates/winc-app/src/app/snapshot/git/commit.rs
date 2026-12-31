//! 提交视图的测试：改动列表、勾选、提交、菜单、提交信息、滚动与固定行、折叠。

use super::*;

use crate::app::SyncState;

mod actions;
mod checks;
mod compose;
mod others;
mod staging;
mod stash;
mod sync;

/// 最近一次提交的完整信息。
fn last_message(repo: &Path) -> String {
    git_output(repo, &["log", "-1", "--format=%B"])
}

#[test]
fn focus_changes_opens_the_list_and_keeps_preview_navigation_there() {
    use winc_keymap::{Custom, KeyCode, Mods, Preset, Stroke, install};

    let Some((mut app, root)) = git_app("git-focus-changes", false) else {
        return;
    };
    assert!(app.run_action(Action::ShowCommit));
    app.edit_field(|field| field.insert("Draft message"));

    let [first, second] = app.commit_files().try_into().unwrap();
    app.open_path(&first);
    assert!(app.run_action(Action::GitShowChanges));
    app.set_sidebar(false);
    install(Preset::Idea, &Custom::default());
    let key = Stroke {
        key: KeyCode::Char('0'),
        mods: if cfg!(target_os = "macos") {
            Mods::META
        } else {
            Mods::ALT
        },
    };
    assert!(app.on_shortcut(key));
    assert!(app.commit_shown());
    assert_eq!(app.focus, Focus::CommitList);
    assert_eq!(app.git.commit.selected.as_ref(), Some(&first));

    app.commit_list_key(&Key::Named(NamedKey::ArrowDown));
    assert_eq!(app.focus, Focus::CommitList);
    // 未跟踪的文件在预览标签中打开文件本身。
    let doc = app.editor.active().unwrap();
    assert!(doc.diff.is_none());
    assert_eq!(doc.path.as_deref(), Some(second.as_path()));
    assert_eq!(app.preview_index(), app.editor.active);

    app.commit_list_key(&Key::Named(NamedKey::Tab));
    assert_eq!(app.focus, Focus::CommitMessage);
    assert_eq!(app.git.commit.message.text(), "Draft message");
    assert!(app.commit_message_key(&Key::Named(NamedKey::Tab), false, false));
    assert_eq!(app.focus, Focus::CommitList);
    assert_eq!(app.git.commit.selected.as_ref(), Some(&second));
    std::fs::remove_dir_all(root).unwrap();
}

/// 截图：提交视图，深浅两套配色。
#[test]
#[ignore]
fn shoot_commit_view() {
    for dark in [false, true] {
        let dir = search_folder(if dark { "commit-dark" } else { "commit-light" });
        if !long_repo(&dir) {
            return;
        }
        std::fs::write(dir.join("src/config.rs"), "pub struct Config;\n").unwrap();
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        std::fs::write(dir.join("docs/notes.md"), "# notes\n").unwrap();
        std::fs::create_dir_all(dir.join("src/core/model")).unwrap();
        std::fs::write(dir.join("src/core/model/user.rs"), "pub struct User;\n").unwrap();
        std::fs::write(dir.join("src/core/model/order.rs"), "pub struct Order;\n").unwrap();
        let mut app = app_with(&dir, dark);
        app.settings_toggle(Setting::GitModule);
        app.run_action(Action::ShowCommit);
        app.edit_field(|f| f.insert("修复配置读取\n\n启动时配置文件不存在不再错误，改用默认值。"));
        // 选中 `src/main.rs`：列表中高亮，右侧预览该文件的差异。
        let main = app.editor.root().unwrap().join("src/main.rs");
        let index = app
            .git
            .status
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .position(|e| e.path == main);
        paint(&mut app);
        app.press_commit(CommitTarget::File(index.unwrap()));
        app.focus = Focus::CommitMessage;
        // 鼠标停在标题行的「Git 日志」按钮上，提示已显示。
        let log = app.commit_parts().tools[0].0;
        app.on_mouse_move(log.x + 4.0, log.y + 4.0);
        app.overlays.tooltip.since = Some(
            std::time::Instant::now()
                - winc_theme::TOOLTIP_DELAY
                - crate::app::animation::TOOLTIP_FADE,
        );
        shoot(&mut app, if dark { "commit-dark" } else { "commit-light" });
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn clicks_on_rows_drawn_before_a_refresh_are_ignored() {
    let Some((mut app, root)) = git_app("git-stale-click", false) else {
        return;
    };
    app.run_action(Action::ShowCommit);
    paint(&mut app);
    let before = app
        .git
        .commit
        .checked(&app.git.status.as_ref().unwrap().entries[0]);
    // 状态在绘制以后刷新过：按上一帧记下的行号点，不处理。
    git_in(&root, &["add", "src/new.rs"]);
    app.git_refresh();
    app.press_commit(CommitTarget::Check(0));
    assert_eq!(
        app.git
            .commit
            .checked(&app.git.status.as_ref().unwrap().entries[0]),
        before
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// 组展开、收起的动画中后台刷新使改动变少：动画记录的行作废，按新的列表绘制，不越界（#1346）。
#[test]
fn a_refresh_during_a_fold_drops_the_outdated_rows() {
    use crate::app::animation::{Clock, TREE_ANIMATION};
    use crate::app::git::commit::CommitMotion;

    let Some((mut app, root)) = git_app("git-commit-fold-refresh", false) else {
        return;
    };
    let extra = ["f1.txt", "f2.txt", "f3.txt"].map(|name| root.join(name));
    for path in &extra {
        std::fs::write(path, "x\n").unwrap();
    }
    app.set_sidebar_view(SidebarView::Commit);
    app.git_refresh();
    paint(&mut app);
    // 测试中没有窗口，动画的时钟直接构造。
    let rows = app.commit_rows();
    app.git.commit.motion = Some(CommitMotion {
        version: app.commit_rows_version(),
        parent: 0,
        count: rows.len() - 1,
        expanding: true,
        clock: Clock::stopped(TREE_ANIMATION, TREE_ANIMATION / 2),
        rows,
    });
    for path in &extra {
        std::fs::remove_file(path).unwrap();
    }
    app.git_refresh();
    paint(&mut app);
    assert!(app.git.commit.motion.is_none());
}

/// 更改列表悬浮搜索：点放大镜弹出，搜索时尊重并允许折叠分组，保留原有分组标题（无匹配显示为空），
/// 输入关键字后失焦仍保留悬浮与筛选，仅 `Esc` 或点击 `×` 时清空并收起。
#[test]
fn commit_filter_floating_respects_folding_and_keeps_groups() {
    use crate::app::{CommitGroup, CommitRow};
    use winit::keyboard::{Key, NamedKey};

    let Some((mut app, root)) = git_app("git-commit-fuzzy-filter", false) else {
        return;
    };
    // 准备一个已跟踪修改（在「更改」组）和一个未跟踪文件（在「未跟踪的文件」组）。
    let tracked = root.join("tracked.rs");
    std::fs::write(&tracked, "fn main() {}\n").unwrap();
    let run_git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {:?} failed", args);
    };
    run_git(&["add", "tracked.rs"]);
    run_git(&["commit", "-m", "add tracked"]);
    std::fs::write(&tracked, "fn main() { println!(\"changed\"); }\n").unwrap();

    let nested = root.join("abandon/addKchOrderDetails.ts");
    std::fs::create_dir_all(nested.parent().unwrap()).unwrap();
    std::fs::write(&nested, "export const x = 1;\n").unwrap();

    app.set_sidebar_view(SidebarView::Commit);
    app.git_refresh();
    paint(&mut app);

    let initial_changes = app.commit_rows().group(CommitGroup::Changes).len();
    assert!(initial_changes >= 1);

    // 默认未打开悬浮搜索框，但放大镜按钮已显示在分支行。
    assert!(app.commit_parts().filter.is_none());
    assert!(
        app.hits
            .commit
            .iter()
            .any(|(_, t)| *t == CommitTarget::FilterToggle)
    );

    // 把「未跟踪的文件」分组折叠起来。
    app.press_commit(CommitTarget::Group(CommitGroup::Untracked));
    app.git.commit.motion = None;

    // 点击放大镜弹出悬浮搜索框并聚焦；空文本时失焦会自动收起。
    app.press_commit(CommitTarget::FilterToggle);
    assert!(app.commit_filter_shown());
    assert!(app.commit_parts().filter.is_some());
    assert_eq!(app.focus, Focus::CommitFilter);
    app.set_focus(Focus::CommitList);
    app.settle_commit_filter();
    assert!(!app.commit_filter_shown());

    // 再次点击放大镜打开并输入模糊关键词 `akod`（只命中未跟踪文件，不命中 tracked.rs）。
    app.press_commit(CommitTarget::FilterToggle);
    app.edit_field(|f| {
        f.set_text("akod");
        true
    });
    paint(&mut app);

    // 1. 「更改」和「未跟踪的文件」两个原有分组标题都必须保留；「更改」匹配 0 个文件。
    let rows = app.commit_rows();
    assert!(rows.iter().any(|r| *r == CommitRow::Group(CommitGroup::Changes)));
    assert!(rows.iter().any(|r| *r == CommitRow::Group(CommitGroup::Untracked)));
    assert_eq!(rows.group(CommitGroup::Changes).len(), 0);
    assert_eq!(rows.group(CommitGroup::Untracked).len(), 1);

    // 2. 原本折叠的「未跟踪的文件」保持折叠，不会强行展开。
    assert!(!rows.iter().any(|r| matches!(r, CommitRow::File { .. })));

    // 3. 搜索期间点击「未跟踪的文件」可正常展开看到匹配文件，再点一次又可折叠。
    app.press_commit(CommitTarget::Group(CommitGroup::Untracked));
    app.git.commit.motion = None;
    let expanded_files: Vec<String> = app
        .commit_rows()
        .iter()
        .filter_map(|row| match row {
            CommitRow::File { index, .. } => app
                .git
                .status
                .as_ref()
                .and_then(|s| s.entries.get(*index))
                .map(|e| e.path.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(expanded_files.len(), 1);
    assert!(expanded_files[0].ends_with("addKchOrderDetails.ts"));

    app.press_commit(CommitTarget::Group(CommitGroup::Untracked));
    app.git.commit.motion = None;
    assert!(!app.commit_rows().iter().any(|r| matches!(r, CommitRow::File { .. })));

    // 4. 输入关键字后操作列表 / 失焦：不收起悬浮框，且保留筛选。
    app.set_focus(Focus::CommitList);
    app.settle_commit_filter();
    assert!(app.commit_filter_shown());
    assert_eq!(app.git.commit.filter.text(), "akod");

    // 5. 列表聚焦状态下按 `Esc` 收起悬浮框并清空筛选，恢复全部更改。
    app.commit_list_key(&Key::Named(NamedKey::Escape));
    assert!(!app.commit_filter_shown());
    assert_eq!(app.git.commit.filter.text(), "");
    assert_eq!(
        app.commit_rows().group(CommitGroup::Changes).len(),
        initial_changes
    );

    // 6. 再次搜索并点击悬浮框右端的 `×`（`FilterClear`）也能清空并收起。
    app.press_commit(CommitTarget::FilterToggle);
    app.edit_field(|f| {
        f.set_text("no_such_file_xyz");
        true
    });
    paint(&mut app);
    // 两个组都没有匹配时，两个组标题仍保留且计数均为 0。
    let empty_rows = app.commit_rows();
    assert!(empty_rows.iter().any(|r| *r == CommitRow::Group(CommitGroup::Changes)));
    assert!(empty_rows.iter().any(|r| *r == CommitRow::Group(CommitGroup::Untracked)));
    assert_eq!(empty_rows.group(CommitGroup::Changes).len(), 0);
    assert_eq!(empty_rows.group(CommitGroup::Untracked).len(), 0);

    app.press_commit(CommitTarget::FilterClear);
    assert!(!app.commit_filter_shown());
    assert_eq!(app.git.commit.filter.text(), "");

    // 7. 暂存区视图下同样在搜索无匹配时保留原有分组标题（「暂存的更改」「更改」）。
    run_git(&["add", "tracked.rs"]);
    app.git.commit.set_staging(true);
    app.git_refresh();
    app.press_commit(CommitTarget::FilterToggle);
    app.edit_field(|f| {
        f.set_text("no_such_file_xyz");
        true
    });
    let staging_rows = app.commit_rows();
    assert!(staging_rows.iter().any(|r| *r == CommitRow::Group(CommitGroup::Staged)));
    assert!(staging_rows.iter().any(|r| *r == CommitRow::Group(CommitGroup::Changes)));
    assert_eq!(staging_rows.group(CommitGroup::Staged).len(), 0);
    assert_eq!(staging_rows.group(CommitGroup::Changes).len(), 0);

    let _ = std::fs::remove_dir_all(&root);
}

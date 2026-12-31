//! 项目文件的测试：打开项目、目录变化写回、另存为、从会话按项目文件恢复、无效的文件。

use super::*;
use crate::app::input::context_menu::{MenuCommand, MenuEntry, MenuTarget};

/// 规范化后的目录 `dir`。
fn canonical(dir: PathBuf) -> PathBuf {
    winc_config::files::canonicalize(&dir).unwrap()
}

/// 项目菜单中列出的命令。
fn project_menu(app: &mut App) -> Vec<MenuCommand> {
    app.open_context_menu(MenuTarget::Project, (10.0, 10.0));
    let menu = app.overlays.context_menu.take().unwrap();
    (menu.entries.into_iter())
        .filter_map(|entry| match entry {
            MenuEntry::Item(command, _) => Some(command),
            _ => None,
        })
        .collect()
}

/// 打开项目文件：第一个目录是打开的目录，其余为附加的目录，窗口用项目文件的名字；之后增减目录
/// 写回项目文件，注释、其他内容和显示名保留。
#[test]
fn a_project_file_opens_its_folders_and_records_changes() {
    let main = canonical(sample_folder("project-main"));
    let docs = canonical(sample_folder("project-docs"));
    let extra = canonical(sample_folder("project-extra"));
    let file = main.join("team.winc-project");
    // 重复的主目录在窗口中只显示一次，载入项目时不能改写文件。
    let text = r#"{
    // 团队项目
    "folders": [
        { "path": "." },
        { "path": "." },
        { "path": "../project-docs", "name": "文档" }
    ],
    "settings": {}
}
"#;
    std::fs::write(&file, text).unwrap();

    let mut app = app_with(&main, false);
    app.open_from_outside(&file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    assert_eq!(app.editor.root(), Some(main.as_path()));
    assert_eq!(app.extra_folders(), std::slice::from_ref(&docs));
    let workspace = app.editor.workspace.as_ref().unwrap();
    assert_eq!(workspace.project(), Some(file.as_path()));
    assert_eq!(workspace.name, "team");
    assert!(
        app.editor
            .documents
            .iter()
            .all(|doc| doc.path.as_deref() != Some(&file))
    );

    // 项目的默认名称取自项目文件，也可以起名或另存为。
    let menu = project_menu(&mut app);
    assert!(menu.contains(&MenuCommand::SaveProjectAs));
    // 窗口内打开（文件树、快速打开）时作为文本编辑。
    app.open_path(&file);
    let active = app.editor.active().and_then(|doc| doc.path.clone());
    assert_eq!(active.as_deref(), Some(file.as_path()));
    assert!(menu.contains(&MenuCommand::RenameGroup));

    app.add_folder(&extra);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.starts_with("{\n    // 团队项目\n"), "{saved}");
    assert!(
        saved.contains("{ \"path\": \"../project-docs\", \"name\": \"文档\" },"),
        "{saved}"
    );
    assert!(
        saved.contains("{ \"path\": \"../project-extra\" }\n    ],\n    \"settings\": {}"),
        "{saved}"
    );
    // 现场和最近列表按项目文件记。
    let session = app.state.session_for(&file).unwrap();
    assert_eq!(session.project.as_deref(), Some(file.as_path()));
    assert_eq!(app.state.recent.first(), Some(&file));

    // 拖动附加顶层目录可重排顺序并写回项目文件，主目录位置与磁盘路径不变。
    let extra_row = app
        .editor
        .workspace
        .as_ref()
        .unwrap()
        .row_of(&extra)
        .unwrap();
    let docs_row = app
        .editor
        .workspace
        .as_ref()
        .unwrap()
        .row_of(&docs)
        .unwrap();
    let tree = app.layout.tree;
    let from_y = tree.y + (extra_row as f32 + 0.5) * winc_theme::TREE_ROW;
    let to_y = tree.y + (docs_row as f32 + 0.1) * winc_theme::TREE_ROW;
    let x = tree.x + 24.0;
    app.panels.tree.drag = Some(crate::app::TreeDrag::new(
        app.editor.workspace.as_ref().unwrap(),
        extra_row,
        (x, from_y),
    ));
    app.drag_tree_item(x, to_y);
    assert!(app.tree_dragging().unwrap().folder_insert.is_some());
    assert_eq!(app.tree_dragging().unwrap().target, None);
    app.release_tree_item();
    assert_eq!(app.editor.root(), Some(main.as_path()));
    assert_eq!(app.extra_folders(), [extra.clone(), docs.clone()]);
    let reordered = winc_config::read_project(&file).unwrap();
    let paths: Vec<_> = reordered
        .iter()
        .map(|f| winc_config::files::canonicalize(&f.path).unwrap())
        .collect();
    assert_eq!(paths, [main.clone(), extra.clone(), docs.clone()]);
    assert_eq!(reordered[2].name.as_deref(), Some("文档"));
    assert!(docs.is_dir() && extra.is_dir());

    // 移除到只剩打开的目录：名字仍是项目的。
    app.remove_folder(&docs);
    app.remove_folder(&extra);
    assert_eq!(app.editor.workspace.as_ref().unwrap().name, "team");
    let folders = winc_config::read_project(&file).unwrap();
    assert_eq!(folders.len(), 1);
    let _ = std::fs::remove_dir_all(&main);
    let _ = std::fs::remove_dir_all(&docs);
    let _ = std::fs::remove_dir_all(&extra);
}

/// 其他编辑器的项目文件只读：按其中的目录打开，以文件名为这一组的名字，增减目录不改写原文件；
/// 可以另存为 Winc 的项目文件。
#[test]
fn foreign_project_files_open_read_only() {
    let main = canonical(sample_folder("project-vscode-main"));
    let docs = canonical(sample_folder("project-vscode-docs"));
    let extra = canonical(sample_folder("project-vscode-extra"));
    let file = main.join("team.code-workspace");
    let text = "{\n  // VS Code\n  \"folders\": [{ \"path\": \".\" }, { \"path\": \"../project-vscode-docs\" }],\n  \"settings\": {}\n}\n";
    std::fs::write(&file, text).unwrap();
    let mut app = blank_app(false);
    app.open_from_outside(&file);
    assert_eq!(app.editor.root(), Some(main.as_path()));
    assert_eq!(app.extra_folders(), std::slice::from_ref(&docs));
    let workspace = app.editor.workspace.as_ref().unwrap();
    assert_eq!(workspace.project(), None);
    assert_eq!(workspace.name, "team");

    app.add_folder(&extra);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    let session = app.state.session_for(&main).unwrap();
    assert_eq!(session.folders, [docs.clone(), extra.clone()]);
    assert_eq!(session.project, None);
    app.save_project_as(main.join("team"));
    let saved = winc_config::read_project(&main.join("team.winc-project")).unwrap();
    assert_eq!(saved.len(), 3);
    for dir in [&main, &docs, &extra] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// 项目管理浮层：左侧图标条已承担项目切换，此处不再重复列出最近项目，只保留纯净的项目管理操作。
#[test]
fn project_switcher_popup_lists_only_project_actions_without_duplicate_recents() {
    use crate::app::{MenuIcon, PopupRow};

    let first = canonical(sample_folder("switcher-first"));
    let second = canonical(sample_folder("switcher-second"));
    let mut app = blank_app(false);
    app.open_folder(&first);
    app.open_folder(&second);

    app.open_project_menu();
    let popup = app.popup().expect("project menu should use custom popup");
    let rows = &popup.levels[0].rows;
    assert!(!rows.iter().any(|row| matches!(row, PopupRow::Section(_))));
    assert!(!rows.iter().any(|row| {
        matches!(
            row,
            PopupRow::Item {
                icon: Some(MenuIcon::ProjectBadge(_)),
                ..
            }
        )
    }));

    let commands = project_menu(&mut app);
    assert!(commands.contains(&MenuCommand::NewWindow));
    assert!(commands.contains(&MenuCommand::OpenFolder));
    assert!(commands.contains(&MenuCommand::RenameGroup));
    assert!(commands.contains(&MenuCommand::CloseFolder));
    assert!(
        !commands
            .iter()
            .any(|cmd| matches!(cmd, MenuCommand::OpenRecent(_)))
    );

    for dir in [&first, &second] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// 左侧项目图标条：单击另一项直接切换且顺序不跳动，单击当前激活图标直接弹出纯净的项目管理菜单。
#[test]
fn project_rail_switches_on_single_click_and_opens_menu_for_active() {
    let alpha = canonical(sample_folder("rail-alpha"));
    let beta = canonical(sample_folder("rail-beta"));
    let mut app = blank_app(false);
    app.open_folder(&alpha);
    app.open_folder(&beta);

    let before: Vec<PathBuf> = app
        .project_rail_indices()
        .into_iter()
        .map(|i| app.state.recent[i].clone())
        .collect();
    assert_eq!(before, vec![alpha.clone(), beta.clone()]);

    let alpha_index = app.state.recent.iter().position(|p| p == &alpha).unwrap();
    app.click_project_rail(alpha_index);
    assert_eq!(app.editor.root(), Some(alpha.as_path()));
    assert!(app.popup().is_none());

    // 再次点击当前激活的项目图标：直接弹出项目管理浮层。
    let active_index = app.state.recent.iter().position(|p| p == &alpha).unwrap();
    app.click_project_rail(active_index);
    assert!(app.popup().is_some());

    let after: Vec<PathBuf> = app
        .project_rail_indices()
        .into_iter()
        .map(|i| app.state.recent[i].clone())
        .collect();
    assert_eq!(after, before);

    for dir in [&alpha, &beta] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// 项目文件列出的目录不可用时，打开项目和增减其他目录都不把它从文件中删除。
#[test]
fn unavailable_folders_stay_in_the_project_file() {
    let main = canonical(sample_folder("project-kept-main"));
    let extra = canonical(sample_folder("project-kept-extra"));
    let file = main.join("team.winc-project");
    let gone = "{ \"path\": \"../project-kept-gone\", \"name\": \"web\" }";
    let text = format!("{{\n    \"folders\": [{{ \"path\": \".\" }}, {gone}]\n}}\n");
    std::fs::write(&file, &text).unwrap();

    let mut app = blank_app(false);
    app.open_path(&main);
    app.open_from_outside(&file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);

    app.add_folder(&extra);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains(gone), "{saved}");
    assert!(saved.contains("project-kept-extra"), "{saved}");
    for dir in [&main, &extra] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

//! The interface in the user's language: English, as Maccy's base, or
//! Chinese, simplified or traditional. The translations are Hepatis's own.
//!
//! Text is looked up by its English. A key may carry a context before a
//! `|` when one English text needs two translations ("Storage|Size:"); the
//! English shown is what follows the `|`.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    ZhHans,
    ZhHant,
}

static LANG: OnceLock<Lang> = OnceLock::new();

/// The language for a BCP 47 tag from the system's preferred languages,
/// such as "zh-Hans-CN", "zh-TW" or "en-GB".
pub fn lang_of(tag: &str) -> Lang {
    let tag = tag.to_ascii_lowercase();
    if !tag.starts_with("zh") {
        return Lang::En;
    }
    let traditional = ["hant", "-tw", "-hk", "-mo"].iter().any(|t| tag.contains(t));
    if traditional { Lang::ZhHant } else { Lang::ZhHans }
}

/// Chooses the language once, at launch, from the preferred languages in
/// order: the first one Hepatis speaks wins.
pub fn choose<'a>(preferred: impl IntoIterator<Item = &'a str>) {
    let lang = preferred
        .into_iter()
        .map(|tag| (tag, lang_of(tag)))
        .find(|(tag, lang)| *lang != Lang::En || tag.to_ascii_lowercase().starts_with("en"))
        .map_or(Lang::En, |(_, lang)| lang);
    let _ = LANG.set(lang);
}

pub fn lang() -> Lang {
    LANG.get().copied().unwrap_or(Lang::En)
}

/// `key` in the chosen language; a text with no translation as it is.
pub fn t(key: &str) -> &str {
    tr(lang(), key)
}

/// `key` in `lang`.
pub fn tr(lang: Lang, key: &str) -> &str {
    let english = key.split_once('|').map_or(key, |(_, english)| english);
    let table = match lang {
        Lang::En => return english,
        Lang::ZhHans => ZH_HANS,
        Lang::ZhHant => ZH_HANT,
    };
    table.iter().find(|(k, _)| *k == key).map_or(english, |(_, text)| text)
}

const ZH_HANS: &[(&str, &str)] = &[
    ("General", "通用"),
    ("Storage", "存储"),
    ("Appearance", "外观"),
    ("Ignore", "忽略"),
    ("Advanced", "高级"),
    ("Open:", "打开："),
    ("Pin:", "固定："),
    ("Delete:", "删除："),
    ("Preview:", "预览："),
    ("Search:", "搜索："),
    ("Behavior:", "行为："),
    ("Exact", "精确"),
    ("Fuzzy", "模糊"),
    ("Regular expressions", "正则表达式"),
    ("Mixed", "混合"),
    ("Paste automatically", "自动粘贴"),
    ("Paste without formatting", "粘贴时去除格式"),
    (
        "Customize the behavior when selecting item:\n• Select with {} pressed to copy item.\n• Select with {} pressed to copy and paste item.\n• Select with {} pressed to copy, clear formatting, and paste item.",
        "自定义选择条目时的行为：\n• 按住 {} 选择：复制条目。\n• 按住 {} 选择：复制并粘贴条目。\n• 按住 {} 选择：复制、去除格式并粘贴条目。",
    ),
    ("Launch at login", "登录时启动"),
    ("Notifications and Sounds", "通知与声音"),
    ("Save:", "保存："),
    ("Files", "文件"),
    ("Images", "图片"),
    ("Text", "文本"),
    ("Change what types of copied content should be stored.", "选择要保存哪些类型的复制内容。"),
    ("Storage|Size:", "条目数："),
    ("Sort by:", "排序方式："),
    ("Time of last copy", "最后复制时间"),
    ("Time of first copy", "首次复制时间"),
    ("Number of copies", "复制次数"),
    ("Popup at:", "弹出位置："),
    ("Cursor", "鼠标指针处"),
    ("Menu icon", "菜单栏图标下"),
    ("Window center", "窗口中央"),
    ("Screen center", "屏幕中央"),
    ("Last position", "上次的位置"),
    ("Active screen", "当前屏幕"),
    ("Pin to:", "固定项位置："),
    ("Top", "顶部"),
    ("Bottom", "底部"),
    ("Image height:", "图片高度："),
    ("Preview delay:", "预览延迟："),
    ("Highlight matches:", "匹配高亮："),
    ("Bold", "粗体"),
    ("Color", "颜色"),
    ("Italic", "斜体"),
    ("Underline", "下划线"),
    ("Open Preview automatically", "自动打开预览"),
    ("Show special symbols", "显示特殊符号"),
    ("Show menu icon", "显示菜单栏图标"),
    ("Clipboard", "剪贴板"),
    ("Scissors", "剪刀"),
    ("Paperclip", "回形针"),
    ("Show recent copy next to menu icon", "在菜单栏图标旁显示最近复制的内容"),
    ("Show search field", "显示搜索栏"),
    ("Always", "始终"),
    ("During search", "搜索时"),
    ("Show title before search field", "在搜索栏前显示标题"),
    ("Show application icons", "显示应用图标"),
    ("Show hex color swatch", "显示十六进制颜色色块"),
    ("Show footer", "显示底栏"),
    (
        "⚠️ Press ⌘, (command+comma) to open preferences when footer is hidden.",
        "⚠️ 隐藏底栏后，可按 ⌘,（Command+逗号）打开设置。",
    ),
    ("Reset", "重置"),
    ("Applications", "应用"),
    ("Pasteboard types", "剪贴板类型"),
    ("Ignore all applications except listed", "忽略除列表中以外的所有应用"),
    (
        "It's possible to ignore copies coming from certain applications.\nPlease note that the way it works is not bullet-proof, so it's better to use pasteboard types when possible.",
        "可以忽略来自特定应用的复制。\n请注意这种方式并非万无一失，能用剪贴板类型时最好用剪贴板类型。",
    ),
    (
        "It's possible to ignore certain pasteboard item types from remembering.\nBy default, some known application-specific types are defined. You can remove them and add any custom types you want.",
        "可以不记录某些剪贴板类型。\n默认已列出一些已知的应用专用类型，你可以删除它们，也可以添加自定义类型。",
    ),
    (
        "It's possible to ignore certain copies from remembering based on defined regular expressions.",
        "可以按正则表达式不记录某些复制内容。",
    ),
    ("Turn off", "暂停记录"),
    (
        "Temporarily ignore all new copies.\nYou can also click the menu icon with ⌥ pressed.\nTo ignore only the next copy, click with ⌥⇧.",
        "暂时忽略所有新的复制。\n也可以按住 ⌥ 点击菜单栏图标。\n若只忽略下一次复制，按住 ⌥⇧ 点击。",
    ),
    ("Clear history on quit", "退出时清除历史"),
    (
        "Automatically remove all unpinned items before quitting the application.",
        "退出应用前自动删除所有未固定的条目。",
    ),
    ("Clear the system clipboard too", "同时清除系统剪贴板"),
    (
        "When enabled, clearing the history would also clear the current system clipboard.",
        "启用后，清除历史时也会清除当前的系统剪贴板。",
    ),
    ("Press shortcut…", "请按快捷键…"),
    ("Clear", "清除"),
    ("Clear all", "全部清除"),
    ("Preferences…", "设置…"),
    ("About", "关于"),
    ("Quit", "退出"),
    (
        "Clear unpinned items.\nSelect with ⇧ to clear all.",
        "清除未固定的条目。\n按住 ⇧ 选择可全部清除。",
    ),
    ("Clear all items.", "清除所有条目。"),
    ("Read more about the application.", "了解本应用的更多信息。"),
    ("Quit the application.", "退出应用。"),
    ("Are you sure you want to clear the history?", "确定要清除历史吗？"),
    ("You can't undo this action.", "此操作无法撤销。"),
    ("Cancel", "取消"),
    ("Don't ask again", "不再询问"),
    ("Dimensions:", "尺寸："),
    ("Size:", "大小："),
    ("First copy time:", "首次复制时间："),
    ("Last copy time:", "最后复制时间："),
    ("Number of copies:", "复制次数："),
    ("Source:", "来源："),
    ("Title:", "标题："),
    ("Page:", "页码："),
    ("Address:", "网址："),
    ("File:", "文件："),
    ("Folder:", "文件夹："),
    ("Window:", "窗口："),
    ("App:", "应用："),
    ("Press {} to pin.", "按 {} 固定。"),
    ("Press {} to unpin.", "按 {} 取消固定。"),
    ("Press {} to delete.", "按 {} 删除。"),
    ("Press {} to show preview.", "按 {} 显示预览。"),
    ("Press {} to hide preview.", "按 {} 隐藏预览。"),
    ("Copy extracted text.", "复制识别出的文字。"),
    ("Edit item", "编辑条目"),
    ("Title", "标题"),
    ("Key", "按键"),
    ("Content", "内容"),
    ("Non-editable content (image or file)", "不可编辑的内容（图片或文件）"),
    ("Text contains paragraphs that are too long to edit.", "文本中有段落过长，无法编辑。"),
    ("Editing will discard all formatting.", "编辑会丢弃所有格式。"),
    ("Done", "完成"),
    ("type to search…", "输入以搜索…"),
    ("Space", "空格"),
    ("bytes", "字节"),
    ("Keep", "保留"),
    ("Kept", "已保留"),
    ("⌘Z to undo", "⌘Z 撤销"),
    ("Image", "图片"),
    ("Keep:", "保留："),
    ("In the popup:", "在弹窗中："),
    ("Keep with ⌘C pressed twice", "连按两次 ⌘C 保留"),
    (
        "Hepatis needs Input Monitoring to see ⌘C. It looks at ⌘C and nothing else.",
        "Hepatis 需要“输入监控”权限才能看到 ⌘C。它只看 ⌘C，不看别的。",
    ),
    ("Open Input Monitoring", "打开“输入监控”"),
    ("No hooks yet.", "还没有钩子。"),
    ("Open Folder", "打开文件夹"),
    (
        "Copy and keep with the shortcut, or press ⌘C twice. For 3 seconds, ⌘Z takes it back.",
        "用快捷键复制并保留，或连按两次 ⌘C。3 秒内按 ⌘Z 可以撤销。",
    ),
    ("Hooks:", "钩子："),
    (
        "Each program in this folder gets every kept copy. Other apps put theirs here when you connect them.",
        "这个文件夹里的每个程序都会收到每一条保留的内容。其他应用在你连接它们时会把自己的钩子放到这里。",
    ),
    ("Recent:", "最近："),
    ("Waiting", "等待中"),
    ("Will try again", "稍后重试"),
    ("Failed", "失败"),
    ("Retry", "重试"),
    ("Discard", "丢弃"),
];

const ZH_HANT: &[(&str, &str)] = &[
    ("General", "通用"),
    ("Storage", "儲存"),
    ("Appearance", "外觀"),
    ("Ignore", "忽略"),
    ("Advanced", "進階"),
    ("Open:", "開啟："),
    ("Pin:", "釘選："),
    ("Delete:", "刪除："),
    ("Preview:", "預覽："),
    ("Search:", "搜尋："),
    ("Behavior:", "行為："),
    ("Exact", "精確"),
    ("Fuzzy", "模糊"),
    ("Regular expressions", "正規表示式"),
    ("Mixed", "混合"),
    ("Paste automatically", "自動貼上"),
    ("Paste without formatting", "貼上時去除格式"),
    (
        "Customize the behavior when selecting item:\n• Select with {} pressed to copy item.\n• Select with {} pressed to copy and paste item.\n• Select with {} pressed to copy, clear formatting, and paste item.",
        "自訂選擇項目時的行為：\n• 按住 {} 選擇：複製項目。\n• 按住 {} 選擇：複製並貼上項目。\n• 按住 {} 選擇：複製、去除格式並貼上項目。",
    ),
    ("Launch at login", "登入時啟動"),
    ("Notifications and Sounds", "通知與聲音"),
    ("Save:", "儲存："),
    ("Files", "檔案"),
    ("Images", "圖片"),
    ("Text", "文字"),
    ("Change what types of copied content should be stored.", "選擇要儲存哪些類型的複製內容。"),
    ("Storage|Size:", "項目數："),
    ("Sort by:", "排序方式："),
    ("Time of last copy", "最後複製時間"),
    ("Time of first copy", "首次複製時間"),
    ("Number of copies", "複製次數"),
    ("Popup at:", "彈出位置："),
    ("Cursor", "滑鼠指標處"),
    ("Menu icon", "選單欄圖示下"),
    ("Window center", "視窗中央"),
    ("Screen center", "螢幕中央"),
    ("Last position", "上次的位置"),
    ("Active screen", "目前螢幕"),
    ("Pin to:", "釘選項目位置："),
    ("Top", "頂部"),
    ("Bottom", "底部"),
    ("Image height:", "圖片高度："),
    ("Preview delay:", "預覽延遲："),
    ("Highlight matches:", "標示相符項目："),
    ("Bold", "粗體"),
    ("Color", "顏色"),
    ("Italic", "斜體"),
    ("Underline", "底線"),
    ("Open Preview automatically", "自動開啟預覽"),
    ("Show special symbols", "顯示特殊符號"),
    ("Show menu icon", "顯示選單欄圖示"),
    ("Clipboard", "剪貼簿"),
    ("Scissors", "剪刀"),
    ("Paperclip", "迴紋針"),
    ("Show recent copy next to menu icon", "在選單欄圖示旁顯示最近複製的內容"),
    ("Show search field", "顯示搜尋欄"),
    ("Always", "始終"),
    ("During search", "搜尋時"),
    ("Show title before search field", "在搜尋欄前顯示標題"),
    ("Show application icons", "顯示 App 圖示"),
    ("Show hex color swatch", "顯示十六進位顏色色塊"),
    ("Show footer", "顯示底欄"),
    (
        "⚠️ Press ⌘, (command+comma) to open preferences when footer is hidden.",
        "⚠️ 隱藏底欄後，可按 ⌘,（Command+逗號）開啟設定。",
    ),
    ("Reset", "重置"),
    ("Applications", "App"),
    ("Pasteboard types", "剪貼簿類型"),
    ("Ignore all applications except listed", "忽略除列表中以外的所有 App"),
    (
        "It's possible to ignore copies coming from certain applications.\nPlease note that the way it works is not bullet-proof, so it's better to use pasteboard types when possible.",
        "可以忽略來自特定 App 的複製。\n請注意這種方式並非萬無一失，能用剪貼簿類型時最好用剪貼簿類型。",
    ),
    (
        "It's possible to ignore certain pasteboard item types from remembering.\nBy default, some known application-specific types are defined. You can remove them and add any custom types you want.",
        "可以不記錄某些剪貼簿類型。\n預設已列出一些已知的 App 專用類型，你可以刪除它們，也可以新增自訂類型。",
    ),
    (
        "It's possible to ignore certain copies from remembering based on defined regular expressions.",
        "可以按正規表示式不記錄某些複製內容。",
    ),
    ("Turn off", "暫停記錄"),
    (
        "Temporarily ignore all new copies.\nYou can also click the menu icon with ⌥ pressed.\nTo ignore only the next copy, click with ⌥⇧.",
        "暫時忽略所有新的複製。\n也可以按住 ⌥ 點選選單欄圖示。\n若只忽略下一次複製，按住 ⌥⇧ 點選。",
    ),
    ("Clear history on quit", "結束時清除歷史"),
    (
        "Automatically remove all unpinned items before quitting the application.",
        "結束 App 前自動刪除所有未釘選的項目。",
    ),
    ("Clear the system clipboard too", "同時清除系統剪貼簿"),
    (
        "When enabled, clearing the history would also clear the current system clipboard.",
        "啟用後，清除歷史時也會清除目前的系統剪貼簿。",
    ),
    ("Press shortcut…", "請按快捷鍵…"),
    ("Clear", "清除"),
    ("Clear all", "全部清除"),
    ("Preferences…", "設定…"),
    ("About", "關於"),
    ("Quit", "結束"),
    (
        "Clear unpinned items.\nSelect with ⇧ to clear all.",
        "清除未釘選的項目。\n按住 ⇧ 選擇可全部清除。",
    ),
    ("Clear all items.", "清除所有項目。"),
    ("Read more about the application.", "瞭解本 App 的更多資訊。"),
    ("Quit the application.", "結束 App。"),
    ("Are you sure you want to clear the history?", "確定要清除歷史嗎？"),
    ("You can't undo this action.", "此操作無法撤銷。"),
    ("Cancel", "取消"),
    ("Don't ask again", "不再詢問"),
    ("Dimensions:", "尺寸："),
    ("Size:", "大小："),
    ("First copy time:", "首次複製時間："),
    ("Last copy time:", "最後複製時間："),
    ("Number of copies:", "複製次數："),
    ("Source:", "來源："),
    ("Title:", "標題："),
    ("Page:", "頁碼："),
    ("Address:", "網址："),
    ("File:", "檔案："),
    ("Folder:", "檔案夾："),
    ("Window:", "視窗："),
    ("App:", "應用："),
    ("Press {} to pin.", "按 {} 釘選。"),
    ("Press {} to unpin.", "按 {} 取消釘選。"),
    ("Press {} to delete.", "按 {} 刪除。"),
    ("Press {} to show preview.", "按 {} 顯示預覽。"),
    ("Press {} to hide preview.", "按 {} 隱藏預覽。"),
    ("Copy extracted text.", "複製識別出的文字。"),
    ("Edit item", "編輯項目"),
    ("Title", "標題"),
    ("Key", "按鍵"),
    ("Content", "內容"),
    ("Non-editable content (image or file)", "不可編輯的內容（圖片或檔案）"),
    ("Text contains paragraphs that are too long to edit.", "文字中有段落過長，無法編輯。"),
    ("Editing will discard all formatting.", "編輯會丟棄所有格式。"),
    ("Done", "完成"),
    ("type to search…", "輸入以搜尋…"),
    ("Space", "空格"),
    ("bytes", "位元組"),
    ("Keep", "保留"),
    ("Kept", "已保留"),
    ("⌘Z to undo", "⌘Z 還原"),
    ("Image", "圖片"),
    ("Keep:", "保留："),
    ("In the popup:", "在彈出視窗中："),
    ("Keep with ⌘C pressed twice", "連按兩次 ⌘C 保留"),
    (
        "Hepatis needs Input Monitoring to see ⌘C. It looks at ⌘C and nothing else.",
        "Hepatis 需要「輸入監控」權限才能看到 ⌘C。它只看 ⌘C，不看別的。",
    ),
    ("Open Input Monitoring", "打開「輸入監控」"),
    ("No hooks yet.", "還沒有掛鉤。"),
    ("Open Folder", "打開檔案夾"),
    (
        "Copy and keep with the shortcut, or press ⌘C twice. For 3 seconds, ⌘Z takes it back.",
        "用快速鍵拷貝並保留，或連按兩次 ⌘C。3 秒內按 ⌘Z 可以還原。",
    ),
    ("Hooks:", "掛鉤："),
    (
        "Each program in this folder gets every kept copy. Other apps put theirs here when you connect them.",
        "這個檔案夾裡的每個程式都會收到每一則保留的內容。其他 App 在你連接它們時會把自己的掛鉤放到這裡。",
    ),
    ("Recent:", "最近："),
    ("Waiting", "等待中"),
    ("Will try again", "稍後重試"),
    ("Failed", "失敗"),
    ("Retry", "重試"),
    ("Discard", "丟棄"),
];
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_tag_picks_the_script() {
        assert_eq!(lang_of("zh-Hans-CN"), Lang::ZhHans);
        assert_eq!(lang_of("zh-CN"), Lang::ZhHans);
        assert_eq!(lang_of("zh-Hant-TW"), Lang::ZhHant);
        assert_eq!(lang_of("zh-HK"), Lang::ZhHant);
        assert_eq!(lang_of("en-GB"), Lang::En);
        assert_eq!(lang_of("de"), Lang::En);
    }

    #[test]
    fn english_is_the_key_and_the_fallback() {
        assert_eq!(tr(Lang::En, "Clear"), "Clear");
        assert_eq!(tr(Lang::ZhHans, "Clear"), "清除");
        assert_eq!(tr(Lang::ZhHant, "Quit"), "結束");
        assert_eq!(tr(Lang::ZhHans, "Not translated"), "Not translated");
        assert_eq!(tr(Lang::En, "Storage|Size:"), "Size:");
        assert_eq!(tr(Lang::ZhHans, "Storage|Size:"), "条目数：");
        assert_eq!(tr(Lang::ZhHans, "Size:"), "大小：");
    }

    #[test]
    fn every_key_is_translated_once_and_keeps_its_placeholders() {
        for table in [ZH_HANS, ZH_HANT] {
            assert_eq!(table.len(), ZH_HANS.len());
            for (i, (key, text)) in table.iter().enumerate() {
                assert!(table[..i].iter().all(|(k, _)| k != key), "{key} twice");
                assert_eq!(key.matches("{}").count(), text.matches("{}").count(), "{key}");
                assert_eq!(key.matches('\n').count(), text.matches('\n').count(), "{key}");
            }
        }
    }
}

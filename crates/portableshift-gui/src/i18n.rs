//! Interface languages. Every text lists all of them, so a missing
//! translation is a compile error.

use std::fmt::Display;

use portableshift_core::Error;
use portableshift_core::plan::Mode;

/// A language the interface is written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    ZhTw,
    ZhCn,
    Ja,
}

/// The language setting: follow the computer, or one fixed language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    System,
    Fixed(Lang),
}

impl Lang {
    pub const ALL: [Self; 4] = [Self::En, Self::ZhTw, Self::ZhCn, Self::Ja];

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::ZhTw => "zh-TW",
            Self::ZhCn => "zh-CN",
            Self::Ja => "ja",
        }
    }

    /// The name of the language in the language itself.
    pub fn own_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::ZhTw => "繁體中文",
            Self::ZhCn => "简体中文",
            Self::Ja => "日本語",
        }
    }

    /// The closest language to a locale such as `zh-Hant-HK` or `ja_JP.UTF-8`.
    pub fn from_locale(locale: &str) -> Self {
        let locale = locale.to_ascii_lowercase().replace('_', "-");
        let mut parts = locale.split(['-', '.', '@']);
        match parts.next().unwrap_or("") {
            "ja" => Self::Ja,
            "zh" => {
                let rest: Vec<&str> = parts.collect();
                let traditional = rest.contains(&"hant")
                    || (!rest.contains(&"hans")
                        && ["tw", "hk", "mo"].iter().any(|r| rest.contains(r)));
                if traditional { Self::ZhTw } else { Self::ZhCn }
            }
            _ => Self::En,
        }
    }
}

impl Language {
    pub fn parse(text: &str) -> Self {
        Lang::ALL
            .into_iter()
            .find(|lang| lang.code() == text)
            .map_or(Self::System, Self::Fixed)
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Fixed(lang) => lang.code(),
        }
    }

    pub fn resolve(self, system: Lang) -> Lang {
        match self {
            Self::System => system,
            Self::Fixed(lang) => lang,
        }
    }
}

macro_rules! texts {
    ($($name:ident: $en:literal | $tw:literal | $cn:literal | $ja:literal;)+) => {
        impl Lang {
            $(pub fn $name(self) -> &'static str {
                match self {
                    Self::En => $en,
                    Self::ZhTw => $tw,
                    Self::ZhCn => $cn,
                    Self::Ja => $ja,
                }
            })+
        }
    };
}

texts! {
    // Header
    video: "Video" | "影片" | "视频" | "動画";
    audio: "Audio" | "音訊" | "音频" | "音声";
    guide: "Transfer guide" | "傳輸指南" | "传输指南" | "転送ガイド";
    settings: "Settings" | "設定" | "设置" | "設定";
    back: "Back" | "返回" | "返回" | "戻る";
    starting_ffmpeg: "Starting FFmpeg…" | "正在啟動 FFmpeg…" | "正在启动 FFmpeg…" | "FFmpeg を起動中…";
    no_ffmpeg: "FFmpeg is not available" | "無法使用 FFmpeg" | "无法使用 FFmpeg" | "FFmpeg を使用できません";

    // Queue
    video_files: "Video files" | "影片檔案" | "视频文件" | "動画ファイル";
    audio_files: "Audio files" | "音訊檔案" | "音频文件" | "音声ファイル";
    clear_list: "Clear list" | "清除清單" | "清空列表" | "一覧を消去";
    add_files: "Add files" | "加入檔案" | "添加文件" | "ファイルを追加";
    add_folder: "Add folder" | "加入資料夾" | "添加文件夹" | "フォルダーを追加";
    drop_video: "Drop video files or folders here" | "將影片檔案或資料夾拖到這裡" | "将视频文件或文件夹拖到这里" | "動画ファイルやフォルダーをここにドロップ";
    drop_video_hint: "MKV, MP4, AVI, WebM and most other video formats" | "支援 MKV、MP4、AVI、WebM 等多數影片格式" | "支持 MKV、MP4、AVI、WebM 等大多数视频格式" | "MKV、MP4、AVI、WebM など、ほとんどの動画形式に対応";
    drop_audio: "Drop audio or video files here" | "將音訊或影片檔案拖到這裡" | "将音频或视频文件拖到这里" | "音声または動画ファイルをここにドロップ";
    drop_audio_hint: "From a video file, PortableShift saves the audio track only" | "影片檔案只會儲存音軌" | "视频文件只会保存音轨" | "動画ファイルからは音声トラックだけを保存します";
    drop_to_add: "Drop to add" | "放開即可加入" | "松开即可添加" | "ドロップして追加";
    reading: "Reading…" | "讀取中…" | "读取中…" | "読み込み中…";
    audio_from_video: "Audio from video" | "取自影片的音訊" | "来自视频的音频" | "動画の音声";
    subtitles: "Subtitles" | "字幕" | "字幕" | "字幕";
    audio_track: "Audio" | "音軌" | "音轨" | "音声";
    no_subtitles: "No subtitles" | "不加字幕" | "不加字幕" | "字幕なし";
    select_file: "Select a file…" | "選擇檔案…" | "选择文件…" | "ファイルを選択…";
    forced: "forced" | "強制" | "强制" | "強制";
    add_to_audio_queue: "Add to the Audio queue" | "加到音訊清單" | "添加到音频列表" | "音声の一覧に追加";
    show_file: "Show the saved file" | "顯示已儲存的檔案" | "显示已保存的文件" | "保存したファイルを表示";
    remove: "Remove from the list" | "從清單移除" | "从列表中移除" | "一覧から削除";
    copied: "Copied without re-encoding" | "直接複製，未重新編碼" | "直接复制，未重新编码" | "再エンコードせずにコピー";
    saved_one: "Saved" | "已儲存" | "已保存" | "保存しました";
    with_subtitles: "with subtitles" | "含字幕" | "含字幕" | "字幕付き";

    // Output panel
    output: "Output" | "輸出" | "输出" | "出力";
    reset: "Reset" | "重設" | "重置" | "リセット";
    video_quality: "Video quality" | "影片品質" | "视频质量" | "動画の画質";
    audio_format: "Audio format" | "音訊格式" | "音频格式" | "音声形式";
    picture: "Picture" | "畫面" | "画面" | "画面";
    fit: "Fit: show the full picture" | "完整：顯示整個畫面" | "适应：显示完整画面" | "全体表示：映像全体を表示";
    fill: "Fill: cut the edges" | "填滿：裁切邊緣" | "填充：裁切边缘" | "画面いっぱい：端を切り取る";
    burn_when_available: "Burn in when available" | "有字幕時燒錄" | "有字幕时烧录" | "字幕があれば焼き込む";
    subtitle_order: "A file beside the video comes first, then the forced or default track." | "優先使用影片旁的字幕檔，其次是強制或預設字幕軌。" | "优先使用视频旁的字幕文件，其次是强制或默认字幕轨。" | "動画と同じ場所の字幕ファイルを優先し、次に強制または既定のトラックを使います。";
    size: "Size" | "大小" | "大小" | "サイズ";
    small: "Small" | "小" | "小" | "小";
    normal: "Normal" | "標準" | "标准" | "標準";
    large: "Large" | "大" | "大" | "大";
    font: "Font" | "字型" | "字体" | "フォント";
    font_hint: "TC, SC and JP set the shapes of Chinese and Japanese characters. For Korean, use Noto Sans." | "TC、SC、JP 決定中文與日文的字形。韓文請使用 Noto Sans。" | "TC、SC、JP 决定中文和日文的字形。韩文请使用 Noto Sans。" | "TC・SC・JP で中国語と日本語の字形が変わります。韓国語には Noto Sans を使ってください。";
    select_font_file: "Select a font file…" | "選擇字型檔…" | "选择字体文件…" | "フォントファイルを選択…";
    save_to: "Save to" | "儲存到" | "保存到" | "保存先";
    select_folder: "Select a folder" | "選擇資料夾" | "选择文件夹" | "フォルダーを選択";
    video_output: "MP4, up to 480 × 272, AAC audio and a thumbnail, in VIDEO." | "VIDEO 資料夾：MP4、最大 480 × 272、AAC 音訊與縮圖。" | "VIDEO 文件夹：MP4、最大 480 × 272、AAC 音频和缩略图。" | "VIDEO フォルダー：MP4、最大 480 × 272、AAC 音声、サムネイル。";
    audio_output: "MP3, M4A or WAV, in MUSIC." | "MUSIC 資料夾：MP3、M4A 或 WAV。" | "MUSIC 文件夹：MP3、M4A 或 WAV。" | "MUSIC フォルダー：MP3、M4A、WAV。";

    // Advanced menu
    advanced: "Advanced" | "進階" | "高级" | "詳細設定";
    custom: "Custom" | "自訂" | "自定义" | "カスタム";
    rate_control: "Rate control" | "位元率控制" | "码率控制" | "レート制御";
    constant_quality: "Constant quality" | "固定品質" | "恒定质量" | "品質を固定";
    average_bit_rate: "Average bit rate" | "平均位元率" | "平均码率" | "平均ビットレート";
    picture_quality: "Picture quality" | "畫質" | "画质" | "画質";
    video_bit_rate: "Video bit rate" | "影像位元率" | "视频码率" | "映像ビットレート";
    peak_bit_rate: "Peak bit rate" | "峰值位元率" | "峰值码率" | "最大ビットレート";
    peak_hint: "Above 4,000 kbps is more than Sony used for 480 × 272." | "超過 4,000 kbps 已高於 Sony 在 480 × 272 使用的數值。" | "超过 4,000 kbps 已高于 Sony 在 480 × 272 使用的数值。" | "4,000 kbps を超えると、Sony が 480 × 272 で使った値より高くなります。";
    sound_bit_rate: "Sound bit rate" | "聲音位元率" | "声音码率" | "音声ビットレート";
    bit_rate: "Bit rate" | "位元率" | "码率" | "ビットレート";
    encoder_speed: "Encoder speed" | "編碼速度" | "编码速度" | "エンコード速度";
    tune: "Tune" | "調校" | "调校" | "チューン";
    tune_none: "None" | "無" | "无" | "なし";
    tune_film: "Film" | "電影" | "电影" | "映画";
    tune_animation: "Animation" | "動畫" | "动画" | "アニメ";
    very_slow: "Very slow" | "極慢" | "极慢" | "非常に遅い";
    slower: "Slower" | "較慢" | "较慢" | "かなり遅い";
    slow: "Slow" | "慢" | "慢" | "遅い";
    medium: "Medium" | "中等" | "中等" | "普通";
    fast: "Fast" | "快" | "快" | "速い";
    keyframe_interval: "Keyframe interval" | "關鍵影格間隔" | "关键帧间隔" | "キーフレーム間隔";
    reference_frames: "Reference frames" | "參考影格" | "参考帧" | "参照フレーム";
    b_frames: "B-frames" | "B 影格" | "B 帧" | "B フレーム";
    file_type: "File type" | "檔案類型" | "文件类型" | "ファイル形式";
    no_copy_hint: "With a chosen bit rate, every file is encoded again." | "指定位元率後，每個檔案都會重新編碼。" | "指定码率后，每个文件都会重新编码。" | "ビットレートを指定すると、すべてのファイルを再エンコードします。";
    reset_to_preset: "Reset to preset" | "還原為預設組合" | "恢复为预设" | "プリセットに戻す";

    // Actions
    stop: "Stop" | "停止" | "停止" | "停止";
    reading_files: "Reading files…" | "正在讀取檔案…" | "正在读取文件…" | "ファイルを読み込み中…";
    convert: "Convert" | "轉換" | "转换" | "変換";
    open_folder: "Open folder" | "開啟資料夾" | "打开文件夹" | "フォルダーを開く";

    // Notices
    subtitle_video_only: "Subtitle files apply to the Video queue only." | "字幕檔只適用於影片清單。" | "字幕文件只适用于视频列表。" | "字幕ファイルは動画の一覧でのみ使えます。";
    add_video_first: "Add the video first. Then add its subtitle file." | "請先加入影片，再加入字幕檔。" | "请先添加视频，再添加字幕文件。" | "先に動画を追加してから、字幕ファイルを追加してください。";
    add_to_audio: "Add to Audio" | "加到音訊" | "添加到音频" | "音声に追加";
    only_this_file: "Changed for this file only." | "只變更了這個檔案。" | "只更改了这个文件。" | "このファイルだけを変更しました。";
    apply_to_series: "Apply to series" | "套用到整個系列" | "应用到整个系列" | "シリーズ全体に適用";
    added_to_audio: "Added to the Audio queue." | "已加到音訊清單。" | "已添加到音频列表。" | "音声の一覧に追加しました。";
    show: "Show" | "顯示" | "显示" | "表示";
    dismiss: "Dismiss" | "關閉" | "关闭" | "閉じる";
    psp_gone_to_folder: "The PSP is disconnected. PortableShift now saves to the folder." | "PSP 已中斷連接，改為儲存到資料夾。" | "PSP 已断开连接，改为保存到文件夹。" | "PSP の接続が切れました。フォルダーに保存します。";
    psp_gone: "The PSP is disconnected. Connect it again, or select a folder." | "PSP 已中斷連接。請重新連接，或選擇資料夾。" | "PSP 已断开连接。请重新连接，或选择文件夹。" | "PSP の接続が切れました。接続し直すか、フォルダーを選択してください。";
    stopped: "Stopped. The finished files are kept." | "已停止。完成的檔案會保留。" | "已停止。已完成的文件会保留。" | "停止しました。完了したファイルは残ります。";
    closing: "Stopping the conversion. Then the window closes." | "正在停止轉換，完成後關閉視窗。" | "正在停止转换，然后关闭窗口。" | "変換を停止してからウィンドウを閉じます。";

    // Close confirmation
    close_title: "A conversion is running" | "正在轉換" | "正在转换" | "変換の実行中です";
    close_body: "If you close PortableShift now, the conversion stops. Finished files are kept." | "現在關閉 PortableShift 會停止轉換。完成的檔案會保留。" | "现在关闭 PortableShift 会停止转换。已完成的文件会保留。" | "今 PortableShift を閉じると変換は停止します。完了したファイルは残ります。";
    keep_converting: "Keep converting" | "繼續轉換" | "继续转换" | "変換を続ける";
    stop_and_close: "Stop and close" | "停止並關閉" | "停止并关闭" | "停止して閉じる";

    // Transfer guide
    step1_title: "Connect the PSP" | "連接 PSP" | "连接 PSP" | "PSP を接続する";
    step1_body: "Connect a USB data cable. On the PSP, select Settings → USB Connection. As an alternative, put the Memory Stick in a card reader." | "接上 USB 傳輸線，在 PSP 上選擇「設定」→「USB 連接」。也可以將 Memory Stick 放入讀卡機。" | "接上 USB 数据线，在 PSP 上选择“设置”→“USB 连接”。也可以把 Memory Stick 放入读卡器。" | "USB データケーブルをつなぎ、PSP で「設定」→「USB 接続」を選びます。メモリースティックをカードリーダーに入れることもできます。";
    step2_title: "Select where to save" | "選擇儲存位置" | "选择保存位置" | "保存先を選ぶ";
    step2_body: "Under Save to, select the PSP. PortableShift then writes the files to the PSP. You can also select a folder on this computer." | "在「儲存到」選擇 PSP，檔案會直接寫入 PSP。也可以選擇電腦上的資料夾。" | "在“保存到”中选择 PSP，文件会直接写入 PSP。也可以选择电脑上的文件夹。" | "「保存先」で PSP を選ぶと、ファイルは PSP に書き込まれます。このコンピューターのフォルダーも選べます。";
    step3_title: "Copy files from a folder" | "從資料夾複製檔案" | "从文件夹复制文件" | "フォルダーからコピーする";
    step3_body: "If you saved to a folder, copy its VIDEO and MUSIC folders to the top level of the PSP. Keep each .THM file next to its video." | "若儲存到資料夾，請將其中的 VIDEO 和 MUSIC 資料夾複製到 PSP 的最上層。.THM 檔案要和對應的影片放在一起。" | "如果保存到了文件夹，请把其中的 VIDEO 和 MUSIC 文件夹复制到 PSP 的根目录。.THM 文件要和对应的视频放在一起。" | "フォルダーに保存した場合は、VIDEO と MUSIC フォルダーを PSP の最上位にコピーします。.THM ファイルは動画と同じ場所に置いてください。";
    step4_title: "Disconnect and play" | "中斷連接並播放" | "断开连接并播放" | "取り外して再生する";
    step4_body: "Eject the drive safely. On the PSP, open Video or Music." | "安全退出磁碟機，然後在 PSP 上開啟「影片」或「音樂」。" | "安全弹出驱动器，然后在 PSP 上打开“视频”或“音乐”。" | "ドライブを安全に取り外し、PSP で「ビデオ」または「ミュージック」を開きます。";
    guide_limits: "Each output file is smaller than 4 GB. A video must be shorter than 6 h 30 min." | "每個輸出檔案小於 4 GB。影片長度須少於 6 小時 30 分。" | "每个输出文件小于 4 GB。视频时长须短于 6 小时 30 分。" | "出力ファイルは 4 GB 未満です。動画は 6 時間 30 分未満にしてください。";

    // Settings screen
    general: "General" | "一般" | "常规" | "一般";
    language: "Language" | "語言" | "语言" | "言語";
    same_as_system: "Same as the system" | "跟隨系統" | "跟随系统" | "システムに合わせる";
    saving: "Saving" | "儲存" | "保存" | "保存";
    default_folder: "Folder on this computer" | "電腦上的資料夾" | "电脑上的文件夹" | "このコンピューターのフォルダー";
    change: "Change" | "變更" | "更改" | "変更";
    auto_psp: "Select a connected PSP automatically" | "自動選用已連接的 PSP" | "自动选用已连接的 PSP" | "接続した PSP を自動で選ぶ";
    open_when_done: "Open the destination after a conversion" | "轉換完成後開啟儲存位置" | "转换完成后打开保存位置" | "変換後に保存先を開く";
    shortcuts: "Keyboard shortcuts" | "鍵盤快速鍵" | "键盘快捷键" | "キーボードショートカット";
    start_or_stop: "Convert or stop" | "轉換或停止" | "转换或停止" | "変換または停止";
    close_or_back: "Close or go back" | "關閉或返回" | "关闭或返回" | "閉じる/戻る";
    about: "About" | "關於" | "关于" | "このアプリについて";
    version: "Version" | "版本" | "版本" | "バージョン";
    subtitle_font: "Subtitle font" | "字幕字型" | "字幕字体" | "字幕フォント";
    included: "Included" | "已內附" | "已内置" | "同梱";
    missing: "Not found" | "找不到" | "未找到" | "見つかりません";
    open_licenses: "Open licences" | "開啟授權文件" | "打开许可文件" | "ライセンスを開く";
    restore_defaults: "Restore default settings" | "還原預設設定" | "恢复默认设置" | "初期設定に戻す";

    // File dialogs
    dialog_add_video: "Add video files" | "加入影片檔案" | "添加视频文件" | "動画ファイルを追加";
    dialog_add_audio: "Add audio or video files" | "加入音訊或影片檔案" | "添加音频或视频文件" | "音声または動画ファイルを追加";
    dialog_add_folders: "Add folders" | "加入資料夾" | "添加文件夹" | "フォルダーを追加";
    dialog_save_to: "Save converted files to" | "轉換後的檔案儲存到" | "转换后的文件保存到" | "変換したファイルの保存先";
    dialog_subtitle: "Select a subtitle file" | "選擇字幕檔" | "选择字幕文件" | "字幕ファイルを選択";
    dialog_font: "Select a font file" | "選擇字型檔" | "选择字体文件" | "フォントファイルを選択";
}

impl Lang {
    /// The name of a track's language from its ISO 639 code.
    pub fn track_language(self, code: &str) -> Option<&'static str> {
        let names: [&'static str; 4] = match code {
            "eng" | "en" => ["English", "英文", "英语", "英語"],
            "chi" | "zho" | "zh" => ["Chinese", "中文", "中文", "中国語"],
            "jpn" | "ja" => ["Japanese", "日文", "日语", "日本語"],
            "kor" | "ko" => ["Korean", "韓文", "韩语", "韓国語"],
            "fre" | "fra" | "fr" => ["French", "法文", "法语", "フランス語"],
            "ger" | "deu" | "de" => ["German", "德文", "德语", "ドイツ語"],
            "spa" | "es" => ["Spanish", "西班牙文", "西班牙语", "スペイン語"],
            "ita" | "it" => ["Italian", "義大利文", "意大利语", "イタリア語"],
            "por" | "pt" => ["Portuguese", "葡萄牙文", "葡萄牙语", "ポルトガル語"],
            "rus" | "ru" => ["Russian", "俄文", "俄语", "ロシア語"],
            _ => return None,
        };
        let index = Self::ALL.iter().position(|&lang| lang == self)?;
        Some(names[index])
    }

    pub fn track_number(self, number: usize) -> String {
        match self {
            Self::En => format!("Track {number}"),
            Self::ZhTw => format!("軌道 {number}"),
            Self::ZhCn => format!("轨道 {number}"),
            Self::Ja => format!("トラック {number}"),
        }
    }

    pub fn channels(self, count: u32) -> String {
        match (self, count) {
            (_, 0) => String::new(),
            (Self::En, 1) => "mono".into(),
            (Self::En, 2) => "stereo".into(),
            (Self::En, n) => format!("{n} ch"),
            (Self::ZhTw, 1) => "單聲道".into(),
            (Self::ZhTw, 2) => "立體聲".into(),
            (Self::ZhTw, n) => format!("{n} 聲道"),
            (Self::ZhCn, 1) => "单声道".into(),
            (Self::ZhCn, 2) => "立体声".into(),
            (Self::ZhCn, n) => format!("{n} 声道"),
            (Self::Ja, 1) => "モノラル".into(),
            (Self::Ja, 2) => "ステレオ".into(),
            (Self::Ja, n) => format!("{n} ch"),
        }
    }

    pub fn subtitle_file(self, name: &str) -> String {
        match self {
            Self::En => format!("File: {name}"),
            Self::ZhTw => format!("檔案：{name}"),
            Self::ZhCn => format!("文件：{name}"),
            Self::Ja => format!("ファイル：{name}"),
        }
    }

    pub fn converting(self, percent: f32) -> String {
        match self {
            Self::En => format!("Converting {percent:.0}%"),
            Self::ZhTw => format!("轉換中 {percent:.0}%"),
            Self::ZhCn => format!("转换中 {percent:.0}%"),
            Self::Ja => format!("変換中 {percent:.0}%"),
        }
    }

    pub fn batch_progress(self, current: usize, total: usize) -> String {
        match self {
            Self::En => format!("File {current} of {total}"),
            Self::ZhTw => format!("第 {current} 個，共 {total} 個"),
            Self::ZhCn => format!("第 {current} 个，共 {total} 个"),
            Self::Ja => format!("{total} 件中 {current} 件目"),
        }
    }

    pub fn queue_summary(self, files: usize, size: &str, done: usize, failed: usize) -> String {
        let mut text = match self {
            Self::En => {
                let noun = if files == 1 { "file" } else { "files" };
                format!("{files} {noun} · {size} · {done} of {files} done")
            }
            Self::ZhTw => format!("{files} 個檔案 · {size} · 已完成 {done} 個"),
            Self::ZhCn => format!("{files} 个文件 · {size} · 已完成 {done} 个"),
            Self::Ja => format!("{files} ファイル · {size} · {done} 件完了"),
        };
        if failed > 0 {
            text += &match self {
                Self::En => format!(" · {failed} failed"),
                Self::ZhTw => format!(" · {failed} 個失敗"),
                Self::ZhCn => format!(" · {failed} 个失败"),
                Self::Ja => format!(" · {failed} 件失敗"),
            };
        }
        text
    }

    fn count(self, mode: Mode, count: usize) -> String {
        match (self, mode) {
            (Self::En, Mode::Video) if count == 1 => "1 video".into(),
            (Self::En, Mode::Video) => format!("{count} videos"),
            (Self::En, Mode::Audio) if count == 1 => "1 audio file".into(),
            (Self::En, Mode::Audio) => format!("{count} audio files"),
            (Self::ZhTw, Mode::Video) => format!("{count} 個影片"),
            (Self::ZhTw, Mode::Audio) => format!("{count} 個音訊"),
            (Self::ZhCn, Mode::Video) => format!("{count} 个视频"),
            (Self::ZhCn, Mode::Audio) => format!("{count} 个音频"),
            (Self::Ja, Mode::Video) => format!("動画 {count} 件"),
            (Self::Ja, Mode::Audio) => format!("音声 {count} 件"),
        }
    }

    pub fn convert_count(self, mode: Mode, count: usize) -> String {
        let count = self.count(mode, count);
        match self {
            Self::En => format!("Convert {count}"),
            Self::ZhTw => format!("轉換 {count}"),
            Self::ZhCn => format!("转换 {count}"),
            Self::Ja => format!("{count}を変換"),
        }
    }

    pub fn convert_again(self, mode: Mode, count: usize) -> String {
        let count = self.count(mode, count);
        match self {
            Self::En => format!("Convert {count} again"),
            Self::ZhTw => format!("重新轉換 {count}"),
            Self::ZhCn => format!("重新转换 {count}"),
            Self::Ja => format!("{count}をもう一度変換"),
        }
    }

    pub fn retry(self, mode: Mode, count: usize) -> String {
        let count = self.count(mode, count);
        match self {
            Self::En => format!("Retry {count}"),
            Self::ZhTw => format!("重試 {count}"),
            Self::ZhCn => format!("重试 {count}"),
            Self::Ja => format!("{count}を再試行"),
        }
    }

    /// The main button while the other queue converts.
    pub fn other_running(self, running: Mode) -> String {
        let queue = match running {
            Mode::Video => self.video(),
            Mode::Audio => self.audio(),
        };
        match self {
            Self::En => format!("{queue} conversion is running"),
            Self::ZhTw => format!("{queue}轉換中"),
            Self::ZhCn => format!("{queue}转换中"),
            Self::Ja => format!("{queue}を変換中"),
        }
    }

    pub fn frames(self, count: u32) -> String {
        match self {
            Self::En => format!("{count} frames"),
            Self::ZhTw => format!("{count} 影格"),
            Self::ZhCn => format!("{count} 帧"),
            Self::Ja => format!("{count} フレーム"),
        }
    }

    pub fn psp_target(self, root: impl Display, free: &str) -> String {
        match self {
            Self::En => format!("PSP ({root}) · {free} free"),
            Self::ZhTw => format!("PSP（{root}）· 可用 {free}"),
            Self::ZhCn => format!("PSP（{root}）· 可用 {free}"),
            Self::Ja => format!("PSP（{root}）・空き {free}"),
        }
    }

    pub fn no_video(self, count: usize) -> String {
        match self {
            Self::En if count == 1 => "1 file has no video. It is not in the Video queue.".into(),
            Self::En => format!("{count} files have no video. They are not in the Video queue."),
            Self::ZhTw => format!("{count} 個檔案沒有影像，未加入影片清單。"),
            Self::ZhCn => format!("{count} 个文件没有画面，未添加到视频列表。"),
            Self::Ja => {
                format!("{count} 件のファイルに映像がないため、動画の一覧に入っていません。")
            }
        }
    }

    fn episodes(self, count: usize) -> String {
        match self {
            Self::En if count == 1 => "1 episode".into(),
            Self::En => format!("{count} episodes"),
            Self::ZhTw | Self::ZhCn => format!("{count} 集"),
            Self::Ja => format!("{count} 話"),
        }
    }

    /// What a series choice did: episodes set, and episodes without a match.
    pub fn series_result(self, applied: usize, missed: usize) -> String {
        let mut parts = Vec::new();
        if applied > 0 {
            let episodes = self.episodes(applied);
            parts.push(match self {
                Self::En => format!("Also set for {episodes}."),
                Self::ZhTw => format!("已一併套用到 {episodes}。"),
                Self::ZhCn => format!("已同时应用到 {episodes}。"),
                Self::Ja => format!("{episodes}にも設定しました。"),
            });
        }
        if missed > 0 {
            let episodes = self.episodes(missed);
            parts.push(match self {
                Self::En => format!("No match for {episodes}. Set those rows by hand."),
                Self::ZhTw => format!("{episodes}找不到對應項目，請手動設定。"),
                Self::ZhCn => format!("{episodes}找不到对应项，请手动设置。"),
                Self::Ja => {
                    format!("{episodes}は一致するものがありません。手動で設定してください。")
                }
            });
        }
        let separator = if self == Self::En { " " } else { "" };
        parts.join(separator)
    }

    pub fn batch_saved(self, saved: usize, total: usize, to_psp: bool) -> String {
        let mut text = match self {
            Self::En => format!("Saved {saved} of {total} files."),
            Self::ZhTw => format!("已儲存 {saved}/{total} 個檔案。"),
            Self::ZhCn => format!("已保存 {saved}/{total} 个文件。"),
            Self::Ja => format!("{total} 件中 {saved} 件を保存しました。"),
        };
        if to_psp {
            text += match self {
                Self::En => " Eject the PSP safely before you remove the cable.",
                Self::ZhTw => "拔除傳輸線前，請先安全退出 PSP。",
                Self::ZhCn => "拔掉数据线前，请先安全弹出 PSP。",
                Self::Ja => "ケーブルを外す前に、PSP を安全に取り外してください。",
            };
        }
        text
    }

    /// A core error in this language. System messages inside it stay as they
    /// are.
    pub fn error(self, error: &Error) -> String {
        if self == Self::En {
            return error.to_string();
        }
        let pick = |tw: &str, cn: &str, ja: &str| -> String {
            match self {
                Self::ZhTw => tw,
                Self::ZhCn => cn,
                Self::En | Self::Ja => ja,
            }
            .to_owned()
        };
        match error {
            Error::MissingTool(name) => pick(
                "找不到 {}。請重新安裝 PortableShift，或將 FFmpeg 加到 PATH。",
                "找不到 {}。请重新安装 PortableShift，或把 FFmpeg 添加到 PATH。",
                "{} が見つかりません。PortableShift を再インストールするか、FFmpeg を PATH に追加してください。",
            )
            .replace("{}", name),
            Error::MissingFeature(name) => pick(
                "這個 FFmpeg 不支援 {}。請使用 PortableShift 內附的 FFmpeg。",
                "这个 FFmpeg 不支持 {}。请使用 PortableShift 自带的 FFmpeg。",
                "この FFmpeg は {} に対応していません。PortableShift に同梱の FFmpeg を使ってください。",
            )
            .replace("{}", name),
            Error::Launch { tool, source } => pick(
                "無法啟動 {tool}。",
                "无法启动 {tool}。",
                "{tool} を起動できません。",
            )
            .replace("{tool}", tool)
                + &source.to_string(),
            Error::ToolTimeout(name) => pick(
                "{} 沒有及時回應。",
                "{} 没有及时响应。",
                "{} から時間内に応答がありません。",
            )
            .replace("{}", name),
            Error::ProbeTimeout => pick(
                "讀取檔案逾時。請確認檔案沒有損壞。",
                "读取文件超时。请确认文件没有损坏。",
                "ファイルの読み込みが時間切れになりました。ファイルが壊れていないか確認してください。",
            ),
            Error::Unreadable { .. } => pick(
                "無法讀取這個檔案。請使用未損壞的音訊或影片檔案。",
                "无法读取这个文件。请使用未损坏的音频或视频文件。",
                "このファイルを読み込めません。壊れていない音声または動画ファイルを使ってください。",
            ),
            Error::Cancelled => pick("已停止。", "已停止。", "停止しました。"),
            Error::FileNotFound => pick("檔案不存在。", "文件不存在。", "ファイルがありません。"),
            Error::UnknownSetting => pick(
                "沒有這個輸出設定。",
                "没有这个输出设置。",
                "この出力設定はありません。",
            ),
            Error::PcmNeedsAudio => pick(
                "WAV 是音訊格式，請選擇音訊。",
                "WAV 是音频格式，请选择音频。",
                "WAV は音声形式です。音声を選んでください。",
            ),
            Error::NoVideoTrack => pick(
                "這個檔案沒有影像，請使用音訊清單。",
                "这个文件没有画面，请使用音频列表。",
                "このファイルには映像がありません。音声の一覧を使ってください。",
            ),
            Error::NoAudioTrack => pick(
                "這個檔案沒有音軌。",
                "这个文件没有音轨。",
                "このファイルには音声トラックがありません。",
            ),
            Error::TrackMissing => pick(
                "檔案中沒有選取的軌道，請另選軌道。",
                "文件中没有所选轨道，请另选轨道。",
                "選択したトラックはこのファイルにありません。別のトラックを選んでください。",
            ),
            Error::SubtitleMissing(file) => pick(
                "無法讀取字幕檔 {}。",
                "无法读取字幕文件 {}。",
                "字幕ファイル {} を読み込めません。",
            )
            .replace("{}", file),
            Error::FontUnreadable(file) => pick(
                "無法讀取字型檔 {}。",
                "无法读取字体文件 {}。",
                "フォントファイル {} を読み込めません。",
            )
            .replace("{}", file),
            Error::SubtitleTooLarge => pick(
                "字幕檔大於 32 MB，請另選檔案。",
                "字幕文件大于 32 MB，请另选文件。",
                "字幕ファイルが 32 MB を超えています。別のファイルを選んでください。",
            ),
            Error::VideoTooLongForPsp => pick(
                "影片超過 6 小時 30 分，請分割成較短的片段。",
                "视频超过 6 小时 30 分，请分割成较短的片段。",
                "動画が 6 時間 30 分を超えています。分割してください。",
            ),
            Error::VideoTooLongForFile => pick(
                "影片太長，無法存成單一 4 GB 檔案，請分割。",
                "视频太长，无法存成单个 4 GB 文件，请分割。",
                "動画が長すぎて 4 GB のファイル 1 つに収まりません。分割してください。",
            ),
            Error::PcmTooLarge => pick(
                "WAV 檔案會超過 4 GB。請改用 MP3，或分割檔案。",
                "WAV 文件会超过 4 GB。请改用 MP3，或分割文件。",
                "WAV ファイルが 4 GB を超えます。MP3 を使うか、分割してください。",
            ),
            Error::Mp3TooLong => pick(
                "MP3 檔案會超過 4 GB，請分割錄音。",
                "MP3 文件会超过 4 GB，请分割录音。",
                "MP3 ファイルが 4 GB を超えます。録音を分割してください。",
            ),
            Error::HdrFiltersMissing => pick(
                "這個 FFmpeg 無法轉換 HDR 影片。請使用 PortableShift 內附的 FFmpeg。",
                "这个 FFmpeg 无法转换 HDR 视频。请使用 PortableShift 自带的 FFmpeg。",
                "この FFmpeg は HDR 動画を変換できません。PortableShift に同梱の FFmpeg を使ってください。",
            ),
            Error::EncodeFailed(detail) => pick(
                "FFmpeg 執行失敗。",
                "FFmpeg 运行失败。",
                "FFmpeg が失敗しました。",
            ) + detail,
            Error::OutputTooLarge => pick(
                "輸出超過 4 GB。請選擇較低的品質，或分割檔案。",
                "输出超过 4 GB。请选择较低的质量，或分割文件。",
                "出力が 4 GB を超えています。画質を下げるか、分割してください。",
            ),
            Error::NoOutputAudio => pick(
                "輸出沒有音軌，未儲存。",
                "输出没有音轨，未保存。",
                "出力に音声トラックがないため、保存しませんでした。",
            ),
            Error::TrackLengthsDiffer => pick(
                "輸出的影像與聲音長度不一致，未儲存。",
                "输出的画面与声音长度不一致，未保存。",
                "出力の映像と音声の長さが違うため、保存しませんでした。",
            ),
            Error::OutputVideoTooLong => pick(
                "輸出超過 6 小時 30 分，請分割影片。",
                "输出超过 6 小时 30 分，请分割视频。",
                "出力が 6 時間 30 分を超えています。動画を分割してください。",
            ),
            Error::ProfileCheckFailed => pick(
                "輸出未通過相容性檢查，未儲存。",
                "输出未通过兼容性检查，未保存。",
                "出力が互換性チェックに合格しなかったため、保存しませんでした。",
            ),
            Error::Io(source) => source.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_system_locales() {
        for (locale, lang) in [
            ("en-US", Lang::En),
            ("fr-FR", Lang::En),
            ("ja-JP", Lang::Ja),
            ("ja_JP.UTF-8", Lang::Ja),
            ("zh-TW", Lang::ZhTw),
            ("zh-HK", Lang::ZhTw),
            ("zh-Hant-CN", Lang::ZhTw),
            ("zh-CN", Lang::ZhCn),
            ("zh-Hans-HK", Lang::ZhCn),
            ("zh", Lang::ZhCn),
        ] {
            assert_eq!(Lang::from_locale(locale), lang, "{locale}");
        }
    }

    #[test]
    fn the_setting_round_trips_and_follows_the_system() {
        for lang in Lang::ALL {
            assert_eq!(Language::parse(lang.code()), Language::Fixed(lang));
        }
        assert_eq!(Language::parse("nonsense"), Language::System);
        assert_eq!(Language::System.resolve(Lang::Ja), Lang::Ja);
        assert_eq!(Language::Fixed(Lang::En).resolve(Lang::Ja), Lang::En);
    }

    #[test]
    fn counts_and_errors_read_in_each_language() {
        assert_eq!(Lang::En.convert_count(Mode::Video, 1), "Convert 1 video");
        assert_eq!(Lang::Ja.retry(Mode::Audio, 2), "音声 2 件を再試行");
        assert_eq!(Lang::ZhCn.subtitle_file("a.srt"), "文件：a.srt");
        assert_eq!(Lang::ZhTw.subtitle_file("a.srt"), "檔案：a.srt");
        for lang in Lang::ALL {
            let text = lang.error(&Error::MissingTool("ffmpeg"));
            assert!(text.contains("ffmpeg") && !text.contains("{}"), "{text}");
        }
    }
}

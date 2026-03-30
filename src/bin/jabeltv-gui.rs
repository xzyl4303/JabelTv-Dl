use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context as AnyhowContext, Result, anyhow};
use crossbeam_channel::{Receiver, Sender, unbounded};
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::{
    Column, Row, button, checkbox, column, container, mouse_area, responsive, row, scrollable,
    slider, svg, text, text_editor, text_input,
};
use iced::widget::svg::Handle as SvgHandle;
use iced::{
    Background, Border, Color, Element, Font, Length, Shadow, Size, Subscription, Task, Theme,
    Vector, application, time, window,
};
use jabeltv::{
    CancelFlag, DownloaderConfig, MAX_SEGMENT_CONCURRENCY, MAX_VIDEO_CONCURRENCY,
    ProgressCallback, ProgressEvent, VideoStage, is_user_canceled_error, new_cancel_flag,
    run_video,
};
use serde::{Deserialize, Serialize};

fn main() -> iced::Result {
    let mut app = application(JabelGuiApp::boot, JabelGuiApp::update, JabelGuiApp::view)
        .title(window_title)
        .theme(app_theme)
        .subscription(JabelGuiApp::subscription)
        .window(window::Settings {
            size: Size::new(1260.0, 820.0),
            min_size: Some(Size::new(960.0, 640.0)),
            ..Default::default()
        })
        .centered()
        .antialiasing(true);

    if let Some(font) = load_preferred_font() {
        app = app.font(font.bytes).default_font(Font::with_name(font.name));
    }

    app.run()
}

fn window_title(state: &JabelGuiApp) -> String {
    format!("JabelTV 桌面版 · {}", state.page.title())
}

#[allow(dead_code)]
fn app_title_cn(state: &JabelGuiApp) -> String {
    format!("JabelTV 桌面版 · {}", state.page.title())
}

#[allow(dead_code)]
fn app_title(state: &JabelGuiApp) -> String {
    format!("JabelTV 桌面版 · {}", state.page.title())
}

fn app_theme(_: &JabelGuiApp) -> Theme {
    Theme::Light
}

fn sidebar_svg_icon(icon: SidebarSvgIcon, color: Color, size: f32) -> Element<'static, Message> {
    svg(sidebar_svg_handle(icon))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_, _| iced::widget::svg::Style { color: Some(color) })
        .into()
}

fn sidebar_svg_handle(icon: SidebarSvgIcon) -> SvgHandle {
    fn build(svg_source: &'static str) -> SvgHandle {
        SvgHandle::from_memory(svg_source.as_bytes())
    }

    match icon {
        SidebarSvgIcon::Menu => {
            static HANDLE: OnceLock<SvgHandle> = OnceLock::new();
            HANDLE
                .get_or_init(|| {
                    build(
                        r#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M5 7.5h14" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>
<path d="M5 12h14" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>
<path d="M5 16.5h14" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>
</svg>"#,
                    )
                })
                .clone()
        }
        SidebarSvgIcon::Downloads => {
            static HANDLE: OnceLock<SvgHandle> = OnceLock::new();
            HANDLE
                .get_or_init(|| {
                    build(
                        r#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M12 4.5v9.5" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>
<path d="M8.5 10.8 12 14.3l3.5-3.5" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>
<path d="M5.5 18.5h13" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>
</svg>"#,
                    )
                })
                .clone()
        }
        SidebarSvgIcon::List => {
            static HANDLE: OnceLock<SvgHandle> = OnceLock::new();
            HANDLE
                .get_or_init(|| {
                    build(
                        r#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M8.5 7.5h10" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>
<path d="M8.5 12h10" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>
<path d="M8.5 16.5h10" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>
<circle cx="5.5" cy="7.5" r="1.1" fill="currentColor"/>
<circle cx="5.5" cy="12" r="1.1" fill="currentColor"/>
<circle cx="5.5" cy="16.5" r="1.1" fill="currentColor"/>
</svg>"#,
                    )
                })
                .clone()
        }
        SidebarSvgIcon::History => {
            static HANDLE: OnceLock<SvgHandle> = OnceLock::new();
            HANDLE
                .get_or_init(|| {
                    build(
                        r#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
<circle cx="12" cy="12" r="7.5" stroke="currentColor" stroke-width="1.8"/>
<path d="M12 8.5v4.2l2.9 1.7" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"#,
                    )
                })
                .clone()
        }
        SidebarSvgIcon::Activity => {
            static HANDLE: OnceLock<SvgHandle> = OnceLock::new();
            HANDLE
                .get_or_init(|| {
                    build(
                        r#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M4.5 12h3.2l2.2-4.5 4 9 2.3-4.5h3.3" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"#,
                    )
                })
                .clone()
        }
        SidebarSvgIcon::Settings => {
            static HANDLE: OnceLock<SvgHandle> = OnceLock::new();
            HANDLE
                .get_or_init(|| {
                    build(
                        r#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M12 9.3a2.7 2.7 0 1 1 0 5.4 2.7 2.7 0 0 1 0-5.4Z" stroke="currentColor" stroke-width="1.8"/>
<path d="M19 12a1 1 0 0 0 .78 1l.18.04a1.8 1.8 0 0 1 0 1.92l-.18.04a1 1 0 0 0-.78 1l.02.19a1.8 1.8 0 0 1-1.36 1.36l-.2-.02a1 1 0 0 0-1 .78l-.03.18a1.8 1.8 0 0 1-1.93 0l-.03-.18a1 1 0 0 0-1-.78l-.2.02a1.8 1.8 0 0 1-1.36-1.36l.02-.2a1 1 0 0 0-.78-1l-.18-.03a1.8 1.8 0 0 1 0-1.93l.18-.03a1 1 0 0 0 .78-1l-.02-.2a1.8 1.8 0 0 1 1.36-1.36l.2.02a1 1 0 0 0 1-.78l.03-.18a1.8 1.8 0 0 1 1.93 0l.03.18a1 1 0 0 0 1 .78l.2-.02A1.8 1.8 0 0 1 19 8.81l-.02.2a1 1 0 0 0 .78 1l.18.03A1.8 1.8 0 0 1 20 12.0" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"#,
                    )
                })
                .clone()
        }
        SidebarSvgIcon::About => {
            static HANDLE: OnceLock<SvgHandle> = OnceLock::new();
            HANDLE
                .get_or_init(|| {
                    build(
                        r#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
<circle cx="12" cy="12" r="7.5" stroke="currentColor" stroke-width="1.8"/>
<path d="M12 10.5v5" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>
<circle cx="12" cy="7.6" r="1.1" fill="currentColor"/>
</svg>"#,
                    )
                })
                .clone()
        }
    }
}

#[derive(Debug)]
struct PreferredFont {
    name: &'static str,
    bytes: Vec<u8>,
}

fn load_preferred_font() -> Option<PreferredFont> {
    const CANDIDATES: &[(&str, &str)] = &[
        ("Microsoft YaHei", r"C:\Windows\Fonts\msyh.ttc"),
        ("Microsoft YaHei", r"C:\Windows\Fonts\msyh.ttf"),
        ("SimHei", r"C:\Windows\Fonts\simhei.ttf"),
        ("SimSun", r"C:\Windows\Fonts\simsun.ttc"),
        ("PingFang SC", "/System/Library/Fonts/PingFang.ttc"),
        (
            "Noto Sans CJK SC",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        ),
        (
            "Noto Sans CJK SC",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.otf",
        ),
    ];

    for (name, path) in CANDIDATES {
        if let Ok(bytes) = fs::read(path) {
            return Some(PreferredFont { name, bytes });
        }
    }

    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Downloads,
    List,
    History,
    Activity,
    Settings,
    About,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::List => "列表",
            Self::History => "历史",
            Self::Downloads => "下载任务",
            Self::Activity => "活动日志",
            Self::Settings => "设置",
            Self::About => "关于",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::List => "查看当前任务、进度和右键操作。",
            Self::History => "保留之前的下载记录，并支持选择性清理。",
            Self::Downloads => "在更现代的桌面界面里管理队列、进度和输出文件。",
            Self::Activity => "查看最近的下载事件、失败原因和任务变化。",
            Self::Settings => "调整并发、输出目录、ffmpeg 行为与持久化配置。",
            Self::About => "共享 Rust 下载核心，桌面端使用 iced 重构。",
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum SidebarSvgIcon {
    Menu,
    Downloads,
    List,
    History,
    Activity,
    Settings,
    About,
}

impl Page {
    fn sidebar_icon(self) -> SidebarSvgIcon {
        match self {
            Self::List => SidebarSvgIcon::List,
            Self::History => SidebarSvgIcon::History,
            Self::Downloads => SidebarSvgIcon::Downloads,
            Self::Activity => SidebarSvgIcon::Activity,
            Self::Settings => SidebarSvgIcon::Settings,
            Self::About => SidebarSvgIcon::About,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TaskStatus {
    Queued,
    Running,
    Finished,
    Failed,
    Skipped,
    Canceled,
}

impl TaskStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Queued => "排队中",
            Self::Running => "进行中",
            Self::Finished => "已完成",
            Self::Failed => "失败",
            Self::Skipped => "已跳过",
            Self::Canceled => "已取消",
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Queued => rgb(120, 128, 145),
            Self::Running => rgb(42, 97, 255),
            Self::Finished => rgb(31, 141, 86),
            Self::Failed => rgb(214, 76, 76),
            Self::Skipped => rgb(188, 140, 34),
            Self::Canceled => rgb(126, 86, 214),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusFilter {
    All,
    Queued,
    Running,
    Completed,
    Failed,
    Canceled,
}

impl StatusFilter {
    const ALL: [Self; 6] = [
        Self::All,
        Self::Queued,
        Self::Running,
        Self::Completed,
        Self::Failed,
        Self::Canceled,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Queued => "排队",
            Self::Running => "运行中",
            Self::Completed => "已完成",
            Self::Failed => "失败",
            Self::Canceled => "已取消",
        }
    }

    fn matches(self, status: TaskStatus) -> bool {
        match self {
            Self::All => true,
            Self::Queued => matches!(status, TaskStatus::Queued),
            Self::Running => matches!(status, TaskStatus::Running),
            Self::Completed => matches!(status, TaskStatus::Finished | TaskStatus::Skipped),
            Self::Failed => matches!(status, TaskStatus::Failed),
            Self::Canceled => matches!(status, TaskStatus::Canceled),
        }
    }
}

#[derive(Debug, Clone)]
struct DownloadTaskView {
    code: String,
    title: Option<String>,
    workspace_dir: PathBuf,
    status: TaskStatus,
    stage_label: String,
    detail: String,
    completed_segments: usize,
    total_segments: usize,
    output_path: Option<PathBuf>,
    error: Option<String>,
}

impl DownloadTaskView {
    fn new(code: String, workspace_dir: PathBuf) -> Self {
        Self {
            code,
            title: None,
            workspace_dir,
            status: TaskStatus::Queued,
            stage_label: "排队中".to_owned(),
            detail: "等待可用的下载线程".to_owned(),
            completed_segments: 0,
            total_segments: 0,
            output_path: None,
            error: None,
        }
    }

    fn progress(&self) -> f32 {
        if self.total_segments > 0 {
            self.completed_segments as f32 / self.total_segments as f32
        } else if matches!(self.status, TaskStatus::Finished | TaskStatus::Skipped) {
            1.0
        } else {
            0.0
        }
    }

    fn progress_text(&self) -> String {
        if self.total_segments > 0 {
            format!(
                "{:.1}% ({}/{})",
                self.progress() * 100.0,
                self.completed_segments,
                self.total_segments
            )
        } else {
            format!("{:.1}%", self.progress() * 100.0)
        }
    }

    fn display_name(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.code)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HistoryEntry {
    id: String,
    code: String,
    title: Option<String>,
    status: TaskStatus,
    stage_label: String,
    detail: String,
    output_path: Option<String>,
    workspace_dir: String,
    recorded_at_unix_ms: u128,
}

impl HistoryEntry {
    fn from_task(task: &DownloadTaskView) -> Self {
        let recorded_at_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or_default();

        Self {
            id: format!("{}-{recorded_at_unix_ms}", task.code),
            code: task.code.clone(),
            title: task.title.clone(),
            status: task.status,
            stage_label: task.stage_label.clone(),
            detail: task.detail.clone(),
            output_path: task
                .output_path
                .as_ref()
                .map(|path| path.display().to_string()),
            workspace_dir: task.workspace_dir.display().to_string(),
            recorded_at_unix_ms,
        }
    }

    fn display_name(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.code)
    }

    fn location_text(&self) -> String {
        self.output_path
            .as_ref()
            .map(|path| format!("输出：{path}"))
            .unwrap_or_else(|| format!("目录：{}", self.workspace_dir))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct HistoryStore {
    entries: Vec<HistoryEntry>,
}

#[derive(Debug, Clone, Copy)]
enum TaskLaunchMode {
    Continue,
    Retry,
}

#[derive(Debug, Clone, Copy)]
enum BatchTaskAction {
    Cancel,
    Continue,
    Retry,
    Delete,
}

#[derive(Debug, Clone)]
struct QueuedTask {
    code: String,
    mode: TaskLaunchMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct DesktopSettings {
    output_root: String,
    video_concurrency: usize,
    segment_concurrency: usize,
    request_retries: usize,
    timeout_seconds: u64,
    page_url_template: String,
    ffmpeg_bin: String,
    video_codec: String,
    audio_codec: String,
    video_bitrate: String,
    ffmpeg_threads: String,
    overwrite: bool,
    keep_intermediate: bool,
    notify_on_task_finished: bool,
    notify_on_task_failed: bool,
    sidebar_collapsed: bool,
    last_codes: String,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        let defaults = DownloaderConfig::default();
        Self {
            output_root: defaults.output_root.display().to_string(),
            video_concurrency: defaults.video_concurrency,
            segment_concurrency: defaults.segment_concurrency,
            request_retries: defaults.request_retries,
            timeout_seconds: defaults.timeout_seconds,
            page_url_template: defaults.page_url_template,
            ffmpeg_bin: defaults.ffmpeg_bin,
            video_codec: defaults.video_codec,
            audio_codec: defaults.audio_codec,
            video_bitrate: String::new(),
            ffmpeg_threads: String::new(),
            overwrite: defaults.overwrite,
            keep_intermediate: defaults.keep_intermediate,
            notify_on_task_finished: true,
            notify_on_task_failed: true,
            sidebar_collapsed: false,
            last_codes: String::new(),
        }
    }
}

impl DesktopSettings {
    fn load() -> Self {
        let Some(path) = settings_path() else {
            return Self::default();
        };

        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };

        let mut settings: Self = toml::from_str(&raw).unwrap_or_default();
        settings.normalize_runtime_defaults();
        settings
    }

    fn save(&self) -> Result<()> {
        let path = settings_path().context("无法确定配置文件路径")?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("创建目录失败：{}", parent.display()))?;
        }

        let raw = toml::to_string_pretty(self).context("序列化设置失败")?;
        fs::write(&path, raw).with_context(|| format!("写入失败：{}", path.display()))?;
        Ok(())
    }

    fn to_downloader_config(&self) -> Result<DownloaderConfig> {
        Ok(DownloaderConfig {
            output_root: PathBuf::from(self.output_root.trim()),
            video_concurrency: self.video_concurrency.max(1),
            segment_concurrency: self.segment_concurrency.max(1),
            request_retries: self.request_retries.max(1),
            timeout_seconds: self.timeout_seconds.max(1),
            page_url_template: self.page_url_template.trim().to_owned(),
            ffmpeg_bin: self.ffmpeg_bin.trim().to_owned(),
            video_codec: self.video_codec.trim().to_owned(),
            audio_codec: self.audio_codec.trim().to_owned(),
            video_bitrate: parse_optional_string(&self.video_bitrate),
            ffmpeg_threads: parse_optional_usize(&self.ffmpeg_threads, "ffmpeg 线程数")?,
            overwrite: self.overwrite,
            keep_intermediate: self.keep_intermediate,
        }
        .normalized())
    }

    fn normalize_runtime_defaults(&mut self) {
        self.video_concurrency = self.video_concurrency.max(1);
        self.video_concurrency = self.video_concurrency.clamp(1, MAX_VIDEO_CONCURRENCY);
        self.segment_concurrency = self.segment_concurrency.clamp(1, MAX_SEGMENT_CONCURRENCY);
        self.request_retries = self.request_retries.max(1);
        self.timeout_seconds = self.timeout_seconds.max(45);
    }
}

fn parse_optional_usize(input: &str, field_name: &str) -> Result<Option<usize>> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let value = trimmed
        .parse::<usize>()
        .with_context(|| format!("{field_name} 填写无效"))?;
    Ok(Some(value))
}

fn parse_optional_string(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn settings_path() -> Option<PathBuf> {
    let base = dirs::config_dir().or_else(|| std::env::current_dir().ok())?;
    Some(base.join("jabeltv").join("desktop-settings.toml"))
}

fn history_path() -> Option<PathBuf> {
    let base = dirs::config_dir().or_else(|| std::env::current_dir().ok())?;
    Some(base.join("jabeltv").join("desktop-history.toml"))
}

impl HistoryStore {
    fn load() -> Self {
        let Some(path) = history_path() else {
            return Self::default();
        };

        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };

        toml::from_str(&raw).unwrap_or_default()
    }

    fn save(&self) -> Result<()> {
        let path = history_path().context("无法确定历史文件路径")?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("创建目录失败：{}", parent.display()))?;
        }

        let raw = toml::to_string_pretty(self).context("序列化历史记录失败")?;
        fs::write(&path, raw).with_context(|| format!("写入失败：{}", path.display()))?;
        Ok(())
    }
}

fn stage_label_cn(stage: &VideoStage) -> &'static str {
    match stage {
        VideoStage::Queued => "排队中",
        VideoStage::FetchingPage => "获取页面",
        VideoStage::ResolvingPlaylist => "解析播放列表",
        VideoStage::DownloadingSegments => "下载分片",
        VideoStage::MergingSegments => "合并分片",
        VideoStage::ProcessingMedia => "处理视频",
        VideoStage::Finished => "已完成",
        VideoStage::Skipped => "已跳过",
        VideoStage::Failed => "失败",
    }
}

fn stage_detail_cn(stage: &VideoStage, detail: &str) -> String {
    match stage {
        VideoStage::Skipped if detail == "Output file already exists" => {
            "输出文件已存在，已跳过".to_owned()
        }
        VideoStage::FetchingPage if detail == "Requesting page" => "正在请求页面".to_owned(),
        VideoStage::ResolvingPlaylist if detail == "Loading master playlist" => {
            "正在加载主播放列表".to_owned()
        }
        VideoStage::ResolvingPlaylist if detail == "Loading media playlist" => {
            "正在加载媒体播放列表".to_owned()
        }
        VideoStage::DownloadingSegments if detail == "Downloading encrypted segments" => {
            "正在下载加密分片".to_owned()
        }
        VideoStage::DownloadingSegments if detail == "Downloading segments" => {
            "正在下载分片".to_owned()
        }
        VideoStage::MergingSegments if detail == "Writing merged transport stream" => {
            "正在合并 transport stream".to_owned()
        }
        VideoStage::ProcessingMedia if detail == "Running ffmpeg" => {
            "正在调用 ffmpeg 处理视频".to_owned()
        }
        VideoStage::Finished if detail == "Completed" => "处理完成".to_owned(),
        _ => detail.to_owned(),
    }
}

#[derive(Debug, Clone)]
enum WorkerMessage {
    Event(ProgressEvent),
    TaskCompleted {
        code: String,
        result: Result<PathBuf, String>,
    },
}

#[derive(Debug, Clone)]
struct TaskRuntime {
    cancel: CancelFlag,
}

#[derive(Debug, Clone)]
enum TaskMenuAction {
    Cancel(String),
    Continue(String),
    Retry(String),
    Delete(String),
}

#[derive(Debug, Clone, Copy)]
enum BannerTone {
    Neutral,
    Success,
    Error,
}

#[derive(Debug, Clone)]
struct Banner {
    text: String,
    tone: BannerTone,
}

#[derive(Debug, Clone, Copy)]
enum TextField {
    OutputRoot,
    PageUrlTemplate,
    FfmpegBin,
    VideoCodec,
    AudioCodec,
    VideoBitrate,
    FfmpegThreads,
}

#[derive(Debug, Clone, Copy)]
enum ToggleField {
    Overwrite,
    KeepIntermediate,
    NotifyOnTaskFinished,
    NotifyOnTaskFailed,
}

#[derive(Debug, Clone, Copy)]
enum SliderField {
    VideoConcurrency,
    SegmentConcurrency,
    RequestRetries,
    TimeoutSeconds,
}

#[derive(Debug, Clone)]
enum Message {
    Tick(Instant),
    Navigate(Page),
    ToggleSidebar,
    StartDownloads,
    SaveSettings,
    DismissBanner,
    EditCodes(text_editor::Action),
    ClearCodes,
    SelectTask(String),
    OpenTaskActions(String),
    TaskAction(TaskMenuAction),
    ToggleTaskSelection(String, bool),
    ClearTaskSelection,
    SelectAllVisibleTasks,
    ApplyBatchTaskAction(BatchTaskAction),
    OpenTaskDirectory(String),
    UpdateTaskSearch(String),
    SelectTaskStatusFilter(StatusFilter),
    OpenHistoryActions(String),
    OpenHistoryDirectory(String),
    QueueHistoryDownload(String),
    FillCodeFromHistory(String),
    SelectAllVisibleHistory,
    ClearHistorySelection,
    UpdateHistorySearch(String),
    SelectHistoryStatusFilter(StatusFilter),
    ToggleHistorySelection(String, bool),
    RemoveHistoryEntry(String),
    ClearSelectedHistory,
    ClearAllHistory,
    ClearFinished,
    ClearActivity,
    BrowseOutputRoot,
    UpdateTextField(TextField, String),
    ToggleField(ToggleField, bool),
    UpdateSlider(SliderField, u16),
}

struct JabelGuiApp {
    page: Page,
    settings: DesktopSettings,
    settings_dirty: bool,
    sidebar_progress: f32,
    sidebar_last_tick: Option<Instant>,
    banner: Option<Banner>,
    codes_editor: text_editor::Content,
    tasks: Vec<DownloadTaskView>,
    selected_task: Option<String>,
    action_task: Option<String>,
    selected_tasks: HashSet<String>,
    task_search: String,
    task_status_filter: StatusFilter,
    history: Vec<HistoryEntry>,
    selected_history: HashSet<String>,
    action_history: Option<String>,
    history_search: String,
    history_status_filter: StatusFilter,
    activity: Vec<String>,
    worker_tx: Sender<WorkerMessage>,
    worker_rx: Receiver<WorkerMessage>,
    pending_tasks: VecDeque<QueuedTask>,
    active_workers: HashMap<String, TaskRuntime>,
}

impl JabelGuiApp {
    fn boot() -> Self {
        let settings = DesktopSettings::load();
        let history = HistoryStore::load();
        let codes_editor = text_editor::Content::with_text(&settings.last_codes);
        let (worker_tx, worker_rx) = unbounded();

        Self {
            page: Page::Downloads,
            sidebar_progress: if settings.sidebar_collapsed { 0.0 } else { 1.0 },
            sidebar_last_tick: None,
            settings,
            settings_dirty: false,
            banner: None,
            codes_editor,
            tasks: Vec::new(),
            selected_task: None,
            action_task: None,
            selected_tasks: HashSet::new(),
            task_search: String::new(),
            task_status_filter: StatusFilter::All,
            history: history.entries,
            selected_history: HashSet::new(),
            action_history: None,
            history_search: String::new(),
            history_status_filter: StatusFilter::All,
            activity: Vec::new(),
            worker_tx,
            worker_rx,
            pending_tasks: VecDeque::new(),
            active_workers: HashMap::new(),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        if self.sidebar_is_animating() {
            time::every(Duration::from_millis(16)).map(Message::Tick)
        } else if self.has_active_work() {
            time::every(Duration::from_millis(120)).map(Message::Tick)
        } else {
            Subscription::none()
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick(instant) => {
                self.drain_worker_messages();
                self.step_sidebar_animation(instant);
            }
            Message::Navigate(page) => {
                self.page = page;
                self.action_task = None;
                self.action_history = None;
            }
            Message::ToggleSidebar => {
                self.settings.sidebar_collapsed = !self.settings.sidebar_collapsed;
                self.sidebar_last_tick = None;
                self.settings_dirty = true;
            }
            Message::StartDownloads => self.start_downloads(),
            Message::SaveSettings => self.persist_settings(),
            Message::DismissBanner => self.banner = None,
            Message::EditCodes(action) => {
                self.codes_editor.perform(action);
                self.settings.last_codes = self.codes_editor.text();
                self.settings_dirty = true;
            }
            Message::ClearCodes => {
                self.codes_editor = text_editor::Content::with_text("");
                self.settings.last_codes.clear();
                self.settings_dirty = true;
            }
            Message::SelectTask(code) => {
                self.selected_task = Some(code);
                self.action_task = None;
            }
            Message::OpenTaskActions(code) => {
                self.selected_task = Some(code.clone());
                self.action_task = Some(code);
            }
            Message::TaskAction(action) => {
                self.action_task = None;
                self.apply_task_action(action);
            }
            Message::ToggleTaskSelection(code, selected) => {
                if selected {
                    self.selected_tasks.insert(code);
                } else {
                    self.selected_tasks.remove(&code);
                }
            }
            Message::ClearTaskSelection => self.selected_tasks.clear(),
            Message::SelectAllVisibleTasks => self.select_all_visible_tasks(),
            Message::ApplyBatchTaskAction(action) => self.apply_batch_task_action(action),
            Message::OpenTaskDirectory(code) => self.open_task_directory(&code),
            Message::UpdateTaskSearch(value) => self.task_search = value,
            Message::SelectTaskStatusFilter(filter) => self.task_status_filter = filter,
            Message::OpenHistoryActions(id) => {
                self.action_history = match self.action_history.as_deref() {
                    Some(current) if current == id => None,
                    _ => Some(id),
                };
            }
            Message::OpenHistoryDirectory(id) => self.open_history_directory(&id),
            Message::QueueHistoryDownload(code) => {
                self.action_history = None;
                self.queue_history_download(&code);
            }
            Message::FillCodeFromHistory(code) => {
                self.action_history = None;
                self.fill_code_from_history(&code);
            }
            Message::SelectAllVisibleHistory => self.select_all_visible_history(),
            Message::ClearHistorySelection => self.selected_history.clear(),
            Message::UpdateHistorySearch(value) => self.history_search = value,
            Message::SelectHistoryStatusFilter(filter) => self.history_status_filter = filter,
            Message::ToggleHistorySelection(id, selected) => {
                if selected {
                    self.selected_history.insert(id);
                } else {
                    self.selected_history.remove(&id);
                }
            }
            Message::RemoveHistoryEntry(id) => self.remove_history_entry(&id),
            Message::ClearSelectedHistory => self.clear_selected_history(),
            Message::ClearAllHistory => self.clear_all_history(),
            Message::ClearFinished => self.clear_finished_tasks(),
            Message::ClearActivity => self.activity.clear(),
            Message::BrowseOutputRoot => {
                if let Some(path) = rfd::FileDialog::new().pick_folder() {
                    self.settings.output_root = path.display().to_string();
                    self.settings_dirty = true;
                }
            }
            Message::UpdateTextField(field, value) => self.update_text_field(field, value),
            Message::ToggleField(field, value) => self.update_toggle_field(field, value),
            Message::UpdateSlider(field, value) => self.update_slider_field(field, value),
        }

        Task::none()
    }

    fn set_banner(&mut self, text: impl Into<String>, tone: BannerTone) {
        self.banner = Some(Banner {
            text: text.into(),
            tone,
        });
    }

    fn append_activity(&mut self, line: impl Into<String>) {
        self.activity.push(line.into());
        if self.activity.len() > 400 {
            let drain = self.activity.len().saturating_sub(400);
            self.activity.drain(0..drain);
        }
    }

    fn save_history(&mut self) {
        let store = HistoryStore {
            entries: self.history.clone(),
        };

        if let Err(error) = store.save() {
            self.set_banner(format!("{error:#}"), BannerTone::Error);
        }
    }

    fn push_history_entry(&mut self, entry: HistoryEntry) {
        self.history.insert(0, entry);
        self.save_history();
    }

    fn record_task_history(&mut self, code: &str) {
        let entry = self
            .tasks
            .iter()
            .find(|task| task.code == code)
            .map(HistoryEntry::from_task);

        if let Some(entry) = entry {
            self.push_history_entry(entry);
        }
    }

    fn remove_history_entry(&mut self, id: &str) {
        let original_len = self.history.len();
        self.history.retain(|entry| entry.id != id);
        self.selected_history.remove(id);
        if self.action_history.as_deref() == Some(id) {
            self.action_history = None;
        }

        if self.history.len() != original_len {
            self.save_history();
            self.set_banner("历史记录已删除", BannerTone::Success);
        }
    }

    fn clear_selected_history(&mut self) {
        if self.selected_history.is_empty() {
            return;
        }

        let selected = self.selected_history.clone();
        self.history.retain(|entry| !selected.contains(&entry.id));
        self.selected_history.clear();
        if self
            .action_history
            .as_deref()
            .is_some_and(|id| !self.history.iter().any(|entry| entry.id == id))
        {
            self.action_history = None;
        }
        self.save_history();
        self.set_banner("已清除选中的历史记录", BannerTone::Success);
    }

    fn clear_all_history(&mut self) {
        if self.history.is_empty() {
            return;
        }

        self.history.clear();
        self.selected_history.clear();
        self.action_history = None;
        self.save_history();
        self.set_banner("历史记录已全部清空", BannerTone::Success);
    }

    fn normalize_task_selection(&mut self) {
        let existing = self
            .tasks
            .iter()
            .map(|task| task.code.clone())
            .collect::<HashSet<_>>();
        self.selected_tasks.retain(|code| existing.contains(code));
    }

    fn visible_task_codes(&self) -> Vec<String> {
        self.tasks
            .iter()
            .filter(|task| self.matches_task_filters(task))
            .map(|task| task.code.clone())
            .collect()
    }

    fn visible_history_ids(&self) -> Vec<String> {
        self.history
            .iter()
            .filter(|entry| self.matches_history_filters(entry))
            .map(|entry| entry.id.clone())
            .collect()
    }

    fn select_all_visible_tasks(&mut self) {
        for code in self.visible_task_codes() {
            self.selected_tasks.insert(code);
        }
    }

    fn select_all_visible_history(&mut self) {
        for id in self.visible_history_ids() {
            self.selected_history.insert(id);
        }
    }

    fn matches_task_filters(&self, task: &DownloadTaskView) -> bool {
        self.task_status_filter.matches(task.status)
            && self.matches_text_query(
                task.display_name(),
                &task.code,
                &task.detail,
                &self.task_search,
            )
    }

    fn matches_history_filters(&self, entry: &HistoryEntry) -> bool {
        self.history_status_filter.matches(entry.status)
            && self.matches_text_query(
                entry.display_name(),
                &entry.code,
                &entry.detail,
                &self.history_search,
            )
    }

    fn matches_text_query(
        &self,
        primary: &str,
        secondary: &str,
        detail: &str,
        query: &str,
    ) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }

        let primary = primary.to_lowercase();
        let secondary = secondary.to_lowercase();
        let detail = detail.to_lowercase();
        primary.contains(&query) || secondary.contains(&query) || detail.contains(&query)
    }

    fn task_output_directory(&self, task: &DownloadTaskView) -> PathBuf {
        task.output_path
            .as_ref()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| task.workspace_dir.clone())
    }

    fn history_output_directory(&self, entry: &HistoryEntry) -> PathBuf {
        entry.output_path
            .as_ref()
            .map(PathBuf::from)
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from(&entry.workspace_dir))
    }

    fn open_directory_path(&mut self, path: PathBuf) {
        if !path.exists() {
            self.set_banner(format!("目录不存在：{}", path.display()), BannerTone::Error);
            return;
        }

        match Command::new("explorer.exe").arg(&path).spawn() {
            Ok(_) => {}
            Err(error) => self.set_banner(format!("打开目录失败：{error}"), BannerTone::Error),
        }
    }

    fn open_task_directory(&mut self, code: &str) {
        let path = self
            .tasks
            .iter()
            .find(|task| task.code == code)
            .map(|task| self.task_output_directory(task));

        if let Some(path) = path {
            self.open_directory_path(path);
        } else {
            self.set_banner("未找到对应任务目录", BannerTone::Error);
        }
    }

    fn open_history_directory(&mut self, id: &str) {
        let path = self
            .history
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| self.history_output_directory(entry));

        if let Some(path) = path {
            self.open_directory_path(path);
        } else {
            self.set_banner("未找到对应历史记录", BannerTone::Error);
        }
    }

    fn queue_history_download(&mut self, code: &str) {
        if self.queue_task(code.to_owned(), TaskLaunchMode::Continue) {
            self.page = Page::List;
            self.schedule_pending_tasks();
            self.set_banner(format!("{code} 已加入下载队列"), BannerTone::Success);
        } else {
            self.page = Page::List;
            self.set_banner(format!("{code} 已在队列中或正在运行"), BannerTone::Neutral);
        }
    }

    fn fill_code_from_history(&mut self, code: &str) {
        let merged = parse_codes(&format!("{}\n{code}", self.codes_editor.text())).join("\n");
        self.codes_editor = text_editor::Content::with_text(&merged);
        self.settings.last_codes = merged;
        self.settings_dirty = true;
        self.page = Page::Downloads;
        self.set_banner(format!("{code} 已回填到下载页"), BannerTone::Success);
    }

    fn apply_batch_task_action(&mut self, action: BatchTaskAction) {
        let codes = self
            .tasks
            .iter()
            .filter(|task| {
                self.selected_tasks.contains(&task.code) && self.matches_task_filters(task)
            })
            .map(|task| task.code.clone())
            .collect::<Vec<_>>();

        if codes.is_empty() {
            return;
        }

        let mut applied = 0usize;
        for code in codes {
            match action {
                BatchTaskAction::Cancel => {
                    if self.is_task_pending(&code) || self.is_task_running(&code) {
                        self.cancel_task(&code);
                        applied += 1;
                    }
                }
                BatchTaskAction::Continue => {
                    if self.tasks.iter().find(|task| task.code == code).is_some_and(|task| {
                        matches!(task.status, TaskStatus::Failed | TaskStatus::Canceled)
                    }) {
                        self.continue_task(&code);
                        applied += 1;
                    }
                }
                BatchTaskAction::Retry => {
                    if self.tasks.iter().find(|task| task.code == code).is_some_and(|task| {
                        matches!(
                            task.status,
                            TaskStatus::Finished
                                | TaskStatus::Skipped
                                | TaskStatus::Failed
                                | TaskStatus::Canceled
                        )
                    }) {
                        self.retry_task(&code);
                        applied += 1;
                    }
                }
                BatchTaskAction::Delete => {
                    if !self.is_task_pending(&code) && !self.is_task_running(&code) {
                        self.delete_task(&code);
                        applied += 1;
                    }
                }
            }
        }

        self.selected_tasks.clear();
        if applied > 0 {
            let action_label = match action {
                BatchTaskAction::Cancel => "批量取消",
                BatchTaskAction::Continue => "批量继续",
                BatchTaskAction::Retry => "批量重试",
                BatchTaskAction::Delete => "批量删除",
            };
            self.set_banner(format!("{action_label}已处理 {applied} 个任务"), BannerTone::Success);
        } else {
            self.set_banner("当前选择没有可执行的批量操作", BannerTone::Neutral);
        }
    }

    fn task_notification_name(&self, task: &DownloadTaskView) -> String {
        task.display_name().trim().to_owned()
    }

    fn summarize_notification_path(path: &Path) -> String {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string())
    }

    fn truncate_notification_detail(detail: &str, limit: usize) -> String {
        let chars = detail.chars().collect::<Vec<_>>();
        if chars.len() <= limit {
            return detail.to_owned();
        }

        let truncated = chars.into_iter().take(limit).collect::<String>();
        format!("{truncated}...")
    }

    fn maybe_notify_task_result(&mut self, code: &str) -> bool {
        let Some(task) = self.tasks.iter().find(|task| task.code == code) else {
            return false;
        };

        match task.status {
            TaskStatus::Finished if self.settings.notify_on_task_finished => {
                let name = self.task_notification_name(task);
                let detail = task
                    .output_path
                    .as_ref()
                    .map(|path| Self::summarize_notification_path(path))
                    .unwrap_or_else(|| "下载完成".to_owned());
                self.set_banner(format!("下载完成：{name} · {detail}"), BannerTone::Success);
                true
            }
            TaskStatus::Failed if self.settings.notify_on_task_failed => {
                let name = self.task_notification_name(task);
                let detail = task
                    .error
                    .as_deref()
                    .map(|error| Self::truncate_notification_detail(error, 72))
                    .unwrap_or_else(|| "任务执行失败".to_owned());
                self.set_banner(format!("下载失败：{name} · {detail}"), BannerTone::Error);
                true
            }
            _ => false,
        }
    }

    fn persist_settings(&mut self) {
        self.settings.last_codes = self.codes_editor.text();
        match self.settings.save() {
            Ok(()) => {
                self.settings_dirty = false;
                self.set_banner("设置已保存", BannerTone::Success);
            }
            Err(error) => self.set_banner(format!("{error:#}"), BannerTone::Error),
        }
    }

    fn start_downloads(&mut self) {
        self.settings.last_codes = self.codes_editor.text();
        let codes = parse_codes(&self.settings.last_codes);
        if codes.is_empty() {
            self.set_banner("请至少输入一个视频番号", BannerTone::Error);
            return;
        }

        if let Err(error) = self.settings.to_downloader_config() {
            self.set_banner(format!("{error:#}"), BannerTone::Error);
            self.page = Page::Settings;
            return;
        }

        match self.settings.save() {
            Ok(()) => self.settings_dirty = false,
            Err(error) => {
                self.set_banner(format!("{error:#}"), BannerTone::Error);
                return;
            }
        }

        let mut added = 0_usize;
        for code in codes {
            if self.queue_task(code, TaskLaunchMode::Continue) {
                added += 1;
            }
        }

        self.page = Page::List;
        if added == 0 {
            self.set_banner("这些任务已经在队列中或正在运行", BannerTone::Neutral);
        } else {
            self.set_banner(format!("已加入 {added} 个任务"), BannerTone::Success);
        }
        self.schedule_pending_tasks();
    }

    fn clear_finished_tasks(&mut self) {
        let selected = self.selected_task.clone();
        let running_codes = self
            .active_workers
            .keys()
            .cloned()
            .collect::<HashSet<_>>();
        let pending_codes = self
            .pending_tasks
            .iter()
            .map(|task| task.code.clone())
            .collect::<HashSet<_>>();

        self.tasks.retain(|task| {
            running_codes.contains(&task.code)
                || pending_codes.contains(&task.code)
                || matches!(task.status, TaskStatus::Queued | TaskStatus::Running)
        });

        if let Some(selected) = selected {
            if !self.tasks.iter().any(|task| task.code == selected) {
                self.selected_task = None;
            }
        }

        self.normalize_task_selection();
    }

    fn drain_worker_messages(&mut self) {
        while let Ok(message) = self.worker_rx.try_recv() {
            match message {
                WorkerMessage::Event(event) => self.handle_progress_event(event),
                WorkerMessage::TaskCompleted { code, result } => {
                    self.handle_task_completion(&code, result);
                }
            }
        }
    }

    fn handle_progress_event(&mut self, event: ProgressEvent) {
        match event {
            ProgressEvent::BatchStarted {
                total,
                video_concurrency,
                segment_concurrency,
            } => {
                self.append_activity(format!(
                    "已启动批量任务，共 {total} 个项目，视频并发 {video_concurrency}，分片并发 {segment_concurrency}"
                ));
            }
            ProgressEvent::VideoQueued { code } => {
                let task = self.ensure_task(&code);
                task.status = TaskStatus::Queued;
                task.stage_label = "排队中".to_owned();
                task.detail = "等待可用的工作线程".to_owned();
                self.append_activity(format!("[{code}] 已加入队列"));
            }
            ProgressEvent::VideoMetadata { code, title } => {
                let task = self.ensure_task(&code);
                task.title = Some(title.clone());
                self.append_activity(format!("[{code}] 标题 -> {title}"));
            }
            ProgressEvent::VideoStage {
                code,
                stage,
                detail,
            } => {
                let detail_cn = stage_detail_cn(&stage, &detail);
                let stage_label = stage_label_cn(&stage).to_owned();
                let task = self.ensure_task(&code);
                task.stage_label = stage_label.clone();
                task.detail = detail_cn.clone();
                task.status = match stage {
                    VideoStage::Queued => TaskStatus::Queued,
                    VideoStage::Finished => TaskStatus::Finished,
                    VideoStage::Skipped => TaskStatus::Skipped,
                    VideoStage::Failed => TaskStatus::Failed,
                    _ => TaskStatus::Running,
                };
                task.error = None;
                self.append_activity(format!("[{code}] {stage_label} - {detail_cn}"));
            }
            ProgressEvent::SegmentProgress {
                code,
                completed,
                total,
            } => {
                let task = self.ensure_task(&code);
                task.status = TaskStatus::Running;
                task.stage_label = "下载分片".to_owned();
                task.detail = format!("已下载 {completed}/{total} 个分片");
                task.completed_segments = completed;
                task.total_segments = total;
            }
            ProgressEvent::VideoFinished { code, output } => {
                let task = self.ensure_task(&code);
                if !matches!(task.status, TaskStatus::Skipped) {
                    task.status = TaskStatus::Finished;
                }
                task.stage_label = task.status.label().to_owned();
                task.detail = format!("输出文件已写入 {}", output.display());
                task.output_path = Some(output.clone());
                task.error = None;
                self.append_activity(format!("[{code}] 已完成 -> {}", output.display()));
            }
            ProgressEvent::VideoFailed { code, error } => {
                let task = self.ensure_task(&code);
                task.status = TaskStatus::Failed;
                task.stage_label = "失败".to_owned();
                task.detail = "下载器返回错误".to_owned();
                task.error = Some(error.clone());
                self.append_activity(format!("[{code}] 失败 - {error}"));
            }
            ProgressEvent::BatchFinished { succeeded, failed } => {
                self.append_activity(format!("批量任务结束：成功 {succeeded}，失败 {failed}"));
            }
        }
    }

    fn ensure_task(&mut self, code: &str) -> &mut DownloadTaskView {
        let workspace_dir = self.default_workspace_dir(code);
        self.ensure_task_with_workspace(code, workspace_dir)
    }

    fn ensure_task_with_workspace(
        &mut self,
        code: &str,
        workspace_dir: PathBuf,
    ) -> &mut DownloadTaskView {
        if let Some(index) = self.tasks.iter().position(|task| task.code == code) {
            self.tasks[index].workspace_dir = workspace_dir;
            return &mut self.tasks[index];
        }

        self.tasks
            .push(DownloadTaskView::new(code.to_owned(), workspace_dir));
        let index = self.tasks.len() - 1;
        &mut self.tasks[index]
    }

    fn stats(&self) -> (usize, usize, usize, usize, usize) {
        let mut queued = 0;
        let mut running = 0;
        let mut finished = 0;
        let mut failed = 0;
        let mut canceled = 0;

        for task in &self.tasks {
            match task.status {
                TaskStatus::Queued => queued += 1,
                TaskStatus::Running => running += 1,
                TaskStatus::Finished | TaskStatus::Skipped => finished += 1,
                TaskStatus::Failed => failed += 1,
                TaskStatus::Canceled => canceled += 1,
            }
        }

        (queued, running, finished, failed, canceled)
    }

    fn batch_progress(&self) -> f32 {
        if self.tasks.is_empty() {
            return 0.0;
        }

        let total = self
            .tasks
            .iter()
            .map(DownloadTaskView::progress)
            .sum::<f32>();
        (total / self.tasks.len() as f32).clamp(0.0, 1.0)
    }

    fn batch_progress_text(&self) -> String {
        if self.tasks.is_empty() {
            return "0.0%".to_owned();
        }

        let completed = self
            .tasks
            .iter()
            .filter(|task| matches!(task.status, TaskStatus::Finished | TaskStatus::Skipped))
            .count();

        format!(
            "{:.1}% ({}/{})",
            self.batch_progress() * 100.0,
            completed,
            self.tasks.len()
        )
    }

    fn selected_task_view(&self) -> Option<&DownloadTaskView> {
        self.selected_task
            .as_deref()
            .and_then(|code| self.tasks.iter().find(|task| task.code == code))
    }

    fn has_active_work(&self) -> bool {
        !self.pending_tasks.is_empty() || !self.active_workers.is_empty()
    }

    fn default_workspace_dir(&self, code: &str) -> PathBuf {
        PathBuf::from(self.settings.output_root.trim()).join(code)
    }

    fn task_workspace_dir(&self, code: &str) -> PathBuf {
        self.tasks
            .iter()
            .find(|task| task.code == code)
            .map(|task| task.workspace_dir.clone())
            .unwrap_or_else(|| self.default_workspace_dir(code))
    }

    fn is_task_pending(&self, code: &str) -> bool {
        self.pending_tasks.iter().any(|task| task.code == code)
    }

    fn is_task_running(&self, code: &str) -> bool {
        self.active_workers.contains_key(code)
    }

    fn queue_task(&mut self, code: String, mode: TaskLaunchMode) -> bool {
        if self.is_task_pending(&code) || self.is_task_running(&code) {
            return false;
        }

        let workspace_dir = self.task_workspace_dir(&code);
        let task = self.ensure_task_with_workspace(&code, workspace_dir);
        task.status = TaskStatus::Queued;
        task.stage_label = "排队中".to_owned();
        task.error = None;
        match mode {
            TaskLaunchMode::Continue => {
                if task.total_segments > 0 && task.completed_segments < task.total_segments {
                    task.detail = "等待继续下载".to_owned();
                } else {
                    task.detail = "等待开始下载".to_owned();
                }
            }
            TaskLaunchMode::Retry => {
                task.detail = "等待重新下载".to_owned();
                task.completed_segments = 0;
                task.total_segments = 0;
                task.output_path = None;
            }
        }

        self.pending_tasks.push_back(QueuedTask {
            code: code.clone(),
            mode,
        });
        self.selected_task = Some(code.clone());
        self.append_activity(format!("[{code}] 已加入任务队列"));
        true
    }

    fn schedule_pending_tasks(&mut self) {
        let max_running = self.settings.video_concurrency.max(1);
        while self.active_workers.len() < max_running {
            let Some(queued) = self.pending_tasks.pop_front() else {
                break;
            };

            let workspace_dir = self.task_workspace_dir(&queued.code);
            let mut config = match self.settings.to_downloader_config() {
                Ok(config) => config,
                Err(error) => {
                    self.set_banner(format!("{error:#}"), BannerTone::Error);
                    self.page = Page::Settings;
                    self.pending_tasks.push_front(queued);
                    break;
                }
            };

            if let Some(parent) = workspace_dir.parent() {
                config.output_root = parent.to_path_buf();
            }

            self.launch_task(queued.code, workspace_dir, config, queued.mode);
        }
    }

    fn launch_task(
        &mut self,
        code: String,
        workspace_dir: PathBuf,
        config: DownloaderConfig,
        mode: TaskLaunchMode,
    ) {
        let cancel = new_cancel_flag();
        self.active_workers.insert(
            code.clone(),
            TaskRuntime {
                cancel: cancel.clone(),
            },
        );

        let task = self.ensure_task_with_workspace(&code, workspace_dir.clone());
        task.status = TaskStatus::Running;
        task.stage_label = "准备中".to_owned();
        task.detail = match mode {
            TaskLaunchMode::Continue => "正在准备任务".to_owned(),
            TaskLaunchMode::Retry => "正在清理旧文件".to_owned(),
        };
        task.error = None;

        spawn_task_worker(
            self.worker_tx.clone(),
            code,
            config,
            workspace_dir,
            mode,
            cancel,
        );
    }

    fn remove_pending_task(&mut self, code: &str) -> bool {
        if let Some(index) = self.pending_tasks.iter().position(|task| task.code == code) {
            self.pending_tasks.remove(index);
            return true;
        }

        false
    }

    fn cancel_task(&mut self, code: &str) {
        self.selected_task = Some(code.to_owned());

        if self.remove_pending_task(code) {
            if let Some(task) = self.tasks.iter_mut().find(|task| task.code == code) {
                task.status = TaskStatus::Canceled;
                task.stage_label = "已取消".to_owned();
                task.detail = "任务已从队列中移除".to_owned();
                task.error = None;
            }
            self.append_activity(format!("[{code}] 已取消排队任务"));
            self.set_banner(format!("{code} 已取消"), BannerTone::Neutral);
            return;
        }

        if let Some(runtime) = self.active_workers.get(code) {
            runtime
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(task) = self.tasks.iter_mut().find(|task| task.code == code) {
                task.status = TaskStatus::Canceled;
                task.stage_label = "取消中".to_owned();
                task.detail = "正在等待当前下载操作结束".to_owned();
            }
            self.append_activity(format!("[{code}] 已请求取消"));
            self.set_banner(format!("{code} 正在取消"), BannerTone::Neutral);
        }
    }

    fn continue_task(&mut self, code: &str) {
        if self.queue_task(code.to_owned(), TaskLaunchMode::Continue) {
            self.schedule_pending_tasks();
            self.set_banner(format!("{code} 已加入继续队列"), BannerTone::Success);
        }
    }

    fn retry_task(&mut self, code: &str) {
        if self.queue_task(code.to_owned(), TaskLaunchMode::Retry) {
            self.schedule_pending_tasks();
            self.set_banner(format!("{code} 已加入重试队列"), BannerTone::Success);
        }
    }

    fn delete_task(&mut self, code: &str) {
        if self.is_task_running(code) || self.is_task_pending(code) {
            self.set_banner("请先取消任务，再进行删除", BannerTone::Neutral);
            return;
        }

        if let Some(index) = self.tasks.iter().position(|task| task.code == code) {
            let task = self.tasks.remove(index);
            let delete_result = remove_task_workspace(&task.workspace_dir);
            self.selected_tasks.remove(code);
            if self.selected_task.as_deref() == Some(code) {
                self.selected_task = None;
            }

            match delete_result {
                Ok(()) => {
                    self.append_activity(format!("[{code}] 已删除任务及缓存文件"));
                    self.set_banner(format!("{code} 已删除"), BannerTone::Success);
                }
                Err(error) => {
                    self.append_activity(format!("[{code}] 删除目录失败 - {error}"));
                    self.set_banner(format!("{error:#}"), BannerTone::Error);
                }
            }
        }
    }

    fn apply_task_action(&mut self, action: TaskMenuAction) {
        match action {
            TaskMenuAction::Cancel(code) => self.cancel_task(&code),
            TaskMenuAction::Continue(code) => self.continue_task(&code),
            TaskMenuAction::Retry(code) => self.retry_task(&code),
            TaskMenuAction::Delete(code) => self.delete_task(&code),
        }
    }

    fn handle_task_completion(&mut self, code: &str, result: Result<PathBuf, String>) {
        self.active_workers.remove(code);

        match result {
            Ok(output) => {
                let task = self.ensure_task(code);
                if !matches!(task.status, TaskStatus::Skipped) {
                    task.status = TaskStatus::Finished;
                }
                task.stage_label = task.status.label().to_owned();
                task.detail = format!("输出文件已写入 {}", output.display());
                task.output_path = Some(output.clone());
                task.error = None;
            }
            Err(error) => {
                let task = self.ensure_task(code);
                if is_user_canceled_error(&error) {
                    task.status = TaskStatus::Canceled;
                    task.stage_label = "已取消".to_owned();
                    task.detail = "任务已取消，可继续或重试".to_owned();
                    task.error = None;
                    self.append_activity(format!("[{code}] 已取消"));
                } else {
                    task.status = TaskStatus::Failed;
                    task.stage_label = "失败".to_owned();
                    task.detail = "任务执行失败，可继续或重试".to_owned();
                    task.error = Some(error.clone());
                    self.append_activity(format!("[{code}] 失败 - {error}"));
                }
            }
        }

        self.record_task_history(code);
        self.schedule_pending_tasks();
        let notified = self.maybe_notify_task_result(code);

        if !notified && !self.has_active_work() {
            let failed = self
                .tasks
                .iter()
                .filter(|task| matches!(task.status, TaskStatus::Failed | TaskStatus::Canceled))
                .count();

            if failed == 0 {
                self.set_banner("当前任务队列已处理完成", BannerTone::Success);
            } else {
                self.set_banner(
                    format!("当前队列已结束，其中有 {failed} 个任务未完成"),
                    BannerTone::Neutral,
                );
            }
        }
    }

    fn update_text_field(&mut self, field: TextField, value: String) {
        match field {
            TextField::OutputRoot => self.settings.output_root = value,
            TextField::PageUrlTemplate => self.settings.page_url_template = value,
            TextField::FfmpegBin => self.settings.ffmpeg_bin = value,
            TextField::VideoCodec => self.settings.video_codec = value,
            TextField::AudioCodec => self.settings.audio_codec = value,
            TextField::VideoBitrate => self.settings.video_bitrate = value,
            TextField::FfmpegThreads => self.settings.ffmpeg_threads = value,
        }

        self.settings_dirty = true;
    }

    fn update_toggle_field(&mut self, field: ToggleField, value: bool) {
        match field {
            ToggleField::Overwrite => self.settings.overwrite = value,
            ToggleField::KeepIntermediate => self.settings.keep_intermediate = value,
            ToggleField::NotifyOnTaskFinished => self.settings.notify_on_task_finished = value,
            ToggleField::NotifyOnTaskFailed => self.settings.notify_on_task_failed = value,
        }

        self.settings_dirty = true;
    }

    fn update_slider_field(&mut self, field: SliderField, value: u16) {
        match field {
            SliderField::VideoConcurrency => self.settings.video_concurrency = value as usize,
            SliderField::SegmentConcurrency => self.settings.segment_concurrency = value as usize,
            SliderField::RequestRetries => self.settings.request_retries = value as usize,
            SliderField::TimeoutSeconds => self.settings.timeout_seconds = value as u64,
        }

        self.settings.normalize_runtime_defaults();
        self.settings_dirty = true;
    }

    fn sidebar_target_progress(&self) -> f32 {
        if self.settings.sidebar_collapsed {
            0.0
        } else {
            1.0
        }
    }

    fn sidebar_is_animating(&self) -> bool {
        (self.sidebar_progress - self.sidebar_target_progress()).abs() > 0.001
    }

    fn step_sidebar_animation(&mut self, now: Instant) {
        let target = self.sidebar_target_progress();
        let delta_seconds = self
            .sidebar_last_tick
            .map(|last| now.saturating_duration_since(last).as_secs_f32())
            .unwrap_or(1.0 / 60.0)
            .clamp(1.0 / 240.0, 0.05);
        self.sidebar_last_tick = Some(now);

        let blend = 1.0 - (-16.0 * delta_seconds).exp();
        self.sidebar_progress += (target - self.sidebar_progress) * blend;

        if (self.sidebar_progress - target).abs() < 0.004 {
            self.sidebar_progress = target;
        }
    }
}

impl JabelGuiApp {
    fn view(&self) -> Element<'_, Message> {
        let root = row![
            self.view_sidebar(),
            container(
                column![
                    self.view_topbar(),
                    self.banner
                        .as_ref()
                        .map(|banner| self.view_banner(banner))
                        .unwrap_or_else(empty_space),
                    self.view_page(),
                ]
                .spacing(16)
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([18, 22]),
        ]
        .height(Length::Fill)
        .width(Length::Fill);

        container(root)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| root_background())
            .into()
    }

    fn view_sidebar(&self) -> Element<'_, Message> {
        let progress = ease_out_cubic(self.sidebar_progress);
        let expanded = progress > 0.58;
        let width = lerp_f32(78.0, 264.0, progress);
        let menu_button_size = lerp_f32(42.0, 48.0, progress);
        let menu_icon_size = lerp_f32(17.0, 18.0, progress);
        let rail_padding_x = lerp_f32(8.0, 10.0, progress) as u16;
        let rail_padding_y = lerp_f32(8.0, 10.0, progress) as u16;
        let section_spacing = lerp_f32(14.0, 18.0, progress);

        let menu_button = button(sidebar_svg_icon(
            SidebarSvgIcon::Menu,
            rgb(42, 97, 255),
            menu_icon_size,
        ))
        .style(sidebar_toggle_button_style)
        .padding(8)
        .width(Length::Fixed(menu_button_size))
        .height(Length::Fixed(menu_button_size))
        .on_press(Message::ToggleSidebar);

        let header: Element<'_, Message> = if expanded {
            row![menu_button, container(text("")).width(Length::Fill)]
                .align_y(Vertical::Center)
                .spacing(12)
                .into()
        } else {
            container(menu_button).center_x(Length::Fill).into()
        };

        let nav_list = column![
            self.view_nav_button(Page::Downloads, progress),
            self.view_nav_button(Page::List, progress),
            self.view_nav_button(Page::History, progress),
            self.view_nav_button(Page::Activity, progress),
            self.view_nav_button(Page::Settings, progress),
            self.view_nav_button(Page::About, progress),
        ]
        .spacing(lerp_f32(10.0, 8.0, progress))
        .align_x(Horizontal::Center);

        let nav: Element<'_, Message> = if expanded {
            container(nav_list)
                .padding([rail_padding_y, rail_padding_x])
                .style(|_| sidebar_rail_style())
                .into()
        } else {
            container(nav_list)
                .padding([rail_padding_y, rail_padding_x])
                .style(|_| sidebar_rail_style())
                .center_x(Length::Fill)
                .into()
        };

        let footer: Element<'_, Message> = if self.has_active_work() {
            container(text(""))
                .width(Length::Fixed(8.0))
                .height(Length::Fixed(8.0))
                .style(|_| compact_status_dot_style(rgb(42, 97, 255)))
                .center_x(Length::Fill)
                .into()
        } else {
            empty_space()
        };

        container(
            column![
                header,
                nav,
                container(text("")).height(Length::Fill),
                footer,
            ]
            .spacing(section_spacing),
        )
            .width(Length::Fixed(width))
            .height(Length::Fill)
            .padding([18, 16])
            .style(|_| sidebar_style())
            .into()
    }

    fn view_nav_button(&self, page: Page, expansion: f32) -> Element<'_, Message> {
        let selected = self.page == page;
        let expanded = expansion > 0.58;
        let icon_color = if selected {
            rgb(42, 97, 255)
        } else {
            rgb(98, 104, 119)
        };

        if expanded {
            button(
                row![
                    container(sidebar_svg_icon(page.sidebar_icon(), icon_color, 16.0))
                        .width(Length::Fixed(28.0))
                        .height(Length::Fixed(28.0))
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .style(move |_| nav_icon_badge_style(selected)),
                    text(page.title())
                        .size(14)
                        .color(if selected {
                            rgba(42, 97, 255, expansion)
                        } else {
                            rgba(50, 57, 71, expansion)
                        })
                        .width(Length::Fill),
                ]
                .spacing(lerp_f32(6.0, 12.0, expansion))
                .align_y(Vertical::Center),
            )
            .width(Length::Fill)
            .padding([
                lerp_f32(8.0, 10.0, expansion) as u16,
                lerp_f32(10.0, 12.0, expansion) as u16,
            ])
            .style(sidebar_nav_button_style(selected, false))
            .on_press(Message::Navigate(page))
            .into()
        } else {
            button(
                container(sidebar_svg_icon(page.sidebar_icon(), icon_color, 16.0))
                    .width(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
            )
            .width(Length::Fixed(44.0))
            .height(Length::Fixed(44.0))
            .padding(0)
            .style(sidebar_nav_button_style(selected, true))
            .on_press(Message::Navigate(page))
            .into()
        }
    }

    fn view_topbar(&self) -> Element<'_, Message> {
        let primary_label = if self.has_active_work() {
            "加入队列"
        } else {
            "开始下载"
        };

        let mut actions = Row::new().spacing(10).align_y(Vertical::Center);
        if self.settings_dirty {
            actions = actions.push(
                button(text("保存设置").size(13))
                    .style(outline_button_style)
                    .padding([11, 16])
                    .on_press(Message::SaveSettings),
            );
        }
        actions = actions.push(
            button(text(primary_label).size(14).color(Color::WHITE))
                .style(primary_button_style)
                .padding([12, 20])
                .on_press(Message::StartDownloads),
        );

        card(
            row![
                column![
                    text(self.page.title())
                        .size(30)
                        .color(rgb(22, 27, 35)),
                    text(self.page.subtitle())
                        .size(14)
                        .color(rgb(111, 118, 136)),
                ]
                .spacing(6)
                .width(Length::Fill),
                actions,
            ]
            .align_y(Vertical::Center)
            .spacing(16),
        )
        .style(|_| topbar_style())
        .padding([18, 22])
        .into()
    }

    fn view_banner(&self, banner: &Banner) -> Element<'_, Message> {
        let banner_text = banner.text.clone();
        let (fill, border_color, text_color) = match banner.tone {
            BannerTone::Neutral => (
                rgba(42, 97, 255, 0.08),
                rgba(42, 97, 255, 0.22),
                rgb(66, 86, 140),
            ),
            BannerTone::Success => (
                rgba(31, 141, 86, 0.09),
                rgba(31, 141, 86, 0.24),
                rgb(30, 116, 73),
            ),
            BannerTone::Error => (
                rgba(214, 76, 76, 0.09),
                rgba(214, 76, 76, 0.22),
                rgb(180, 59, 59),
            ),
        };

        container(
            row![
                text(banner_text).size(13).color(text_color).width(Length::Fill),
                button(text("关闭").size(12))
                    .style(ghost_button_style)
                    .padding([8, 12])
                    .on_press(Message::DismissBanner),
            ]
            .align_y(Vertical::Center)
            .spacing(12),
        )
        .padding([12, 16])
        .style(move |_| tinted_surface_style(fill, border_color))
        .into()
    }

    fn view_page(&self) -> Element<'_, Message> {
        match self.page {
            Page::Downloads => self.view_downloads_page(),
            Page::List => self.view_list_page(),
            Page::History => self.view_history_page_enhanced(),
            Page::Activity => self.view_activity_page(),
            Page::Settings => self.view_settings_page(),
            Page::About => self.view_about_page(),
        }
    }

    fn view_downloads_page(&self) -> Element<'_, Message> {
        let content = column![
            self.view_overview_strip(),
            self.view_downloads_body(),
        ]
        .spacing(18);

        scrollable(content).height(Length::Fill).into()
    }

    fn view_list_page(&self) -> Element<'_, Message> {
        let mut content = Column::new()
            .spacing(18)
            .push(self.view_overview_strip());

        if self.selected_task_view().is_some() {
            content = content.push(self.view_selected_task_panel());
        }

        content = content.push(self.view_tasks_section_enhanced());

        scrollable(content).height(Length::Fill).into()
    }

    fn view_downloads_body(&self) -> Element<'_, Message> {
        let app = self;
        responsive(move |size| {
            let upper: Element<'_, Message> = if size.width > 1080.0 {
                row![
                    container(app.view_input_panel()).width(Length::FillPortion(3)),
                    container(app.view_summary_panel()).width(Length::FillPortion(2)),
                ]
                .spacing(16)
                .into()
            } else {
                column![app.view_input_panel(), app.view_summary_panel()]
                    .spacing(16)
                    .into()
            };

            Column::new().spacing(16).push(upper).into()
        })
        .into()
    }

    fn view_overview_strip(&self) -> Element<'_, Message> {
        let (queued, running, finished, failed, canceled) = self.stats();
        let app = self;

        responsive(move |size| {
            if size.width > 1200.0 {
                row![
                    app.view_metric_card("队列", &queued.to_string(), "待启动的任务", rgb(126, 86, 214)),
                    app.view_metric_card("运行中", &running.to_string(), "正在抓取与转码", rgb(42, 97, 255)),
                    app.view_metric_card("已完成", &finished.to_string(), "已写入输出目录", rgb(31, 141, 86)),
                    app.view_metric_card("异常", &failed.to_string(), "需要继续或重试", rgb(214, 76, 76)),
                    app.view_metric_card("已取消", &canceled.to_string(), "用户主动停止", rgb(126, 86, 214)),
                ]
                .spacing(12)
                .into()
            } else if size.width > 760.0 {
                column![
                    row![
                        app.view_metric_card("队列", &queued.to_string(), "待启动的任务", rgb(126, 86, 214)),
                        app.view_metric_card("运行中", &running.to_string(), "正在抓取与转码", rgb(42, 97, 255)),
                        app.view_metric_card("已完成", &finished.to_string(), "已写入输出目录", rgb(31, 141, 86)),
                    ]
                    .spacing(12),
                    row![
                        app.view_metric_card("异常", &failed.to_string(), "需要继续或重试", rgb(214, 76, 76)),
                        app.view_metric_card("已取消", &canceled.to_string(), "用户主动停止", rgb(126, 86, 214)),
                    ]
                    .spacing(12),
                ]
                .spacing(12)
                .into()
            } else {
                column![
                    app.view_metric_card("队列", &queued.to_string(), "待启动的任务", rgb(126, 86, 214)),
                    app.view_metric_card("运行中", &running.to_string(), "正在抓取与转码", rgb(42, 97, 255)),
                    app.view_metric_card("已完成", &finished.to_string(), "已写入输出目录", rgb(31, 141, 86)),
                    app.view_metric_card("异常", &failed.to_string(), "需要继续或重试", rgb(214, 76, 76)),
                    app.view_metric_card("已取消", &canceled.to_string(), "用户主动停止", rgb(126, 86, 214)),
                ]
                .spacing(10)
                .into()
            }
        })
        .into()
    }

    fn view_metric_card(
        &self,
        title: &str,
        value: &str,
        caption: &str,
        accent: Color,
    ) -> Element<'_, Message> {
        let title = title.to_owned();
        let value = value.to_owned();
        let caption = caption.to_owned();

        container(
            column![
                text(title).size(12).color(rgb(106, 113, 130)),
                text(value).size(28).color(accent),
                text(caption).size(12).color(rgb(117, 124, 141)),
            ]
            .spacing(8),
        )
        .padding([16, 18])
        .style(|_| card_style())
        .width(Length::Fill)
        .into()
    }

    fn view_input_panel(&self) -> Element<'_, Message> {
        let batch_count = parse_codes(&self.settings.last_codes).len();

        card(
            column![
                text("批量输入").size(20).color(rgb(27, 32, 41)),
                text("支持空格、逗号和换行分隔，适合一次排进整批任务。")
                    .size(13)
                    .color(rgb(106, 114, 132)),
                text_editor(&self.codes_editor)
                    .placeholder("ABP-123\nIPX-001\nMIDV-901")
                    .height(180)
                    .on_action(Message::EditCodes)
                    .style(editor_style)
                    .padding(14),
                row![
                    text(format!("检测到 {batch_count} 个唯一番号"))
                        .size(13)
                        .color(rgb(94, 102, 120))
                        .width(Length::Fill),
                    button(text("清空").size(12))
                        .style(ghost_button_style)
                        .padding([8, 12])
                        .on_press(Message::ClearCodes),
                ]
                .align_y(Vertical::Center),
            ]
            .spacing(12),
        )
        .style(|_| card_style())
        .padding([20, 20])
        .into()
    }

    fn view_summary_panel(&self) -> Element<'_, Message> {
        let (queued, running, finished, failed, canceled) = self.stats();

        card(
            column![
                text("当前批次进度").size(20).color(rgb(27, 32, 41)),
                self.view_block_progress(
                    self.batch_progress(),
                    self.batch_progress_text(),
                    rgb(42, 97, 255),
                    28,
                ),
                divider(),
                text("概览").size(18).color(rgb(27, 32, 41)),
                self.view_stat_line("排队中", queued, rgb(120, 128, 145)),
                self.view_stat_line("进行中", running, rgb(42, 97, 255)),
                self.view_stat_line("已完成", finished, rgb(31, 141, 86)),
                self.view_stat_line("失败", failed, rgb(214, 76, 76)),
                self.view_stat_line("已取消", canceled, rgb(126, 86, 214)),
                divider(),
                text("当前配置").size(15).color(rgb(39, 45, 56)),
                self.view_summary_line("输出目录", &self.settings.output_root),
                self.view_summary_line("视频并发", &self.settings.video_concurrency.to_string()),
                self.view_summary_line("分片并发", &self.settings.segment_concurrency.to_string()),
                self.view_summary_line("ffmpeg", &self.settings.ffmpeg_bin),
            ]
            .spacing(12),
        )
        .style(|_| card_style())
        .padding([20, 20])
        .into()
    }

    fn view_selected_task_panel(&self) -> Element<'_, Message> {
        let Some(task) = self.selected_task_view() else {
            return empty_space();
        };

        let running = self.is_task_running(&task.code);
        let pending = self.is_task_pending(&task.code);
        let can_continue = !running
            && !pending
            && matches!(task.status, TaskStatus::Failed | TaskStatus::Canceled);
        let can_retry = !running
            && !pending
            && matches!(
                task.status,
                TaskStatus::Finished
                    | TaskStatus::Skipped
                    | TaskStatus::Failed
                    | TaskStatus::Canceled
            );

        let actions: Element<'_, Message> = row![
            button(text("打开目录").size(12))
                .style(outline_button_style)
                .padding([10, 14])
                .on_press(Message::OpenTaskDirectory(task.code.clone())),
            button(text("取消任务").size(12))
                .style(ghost_button_style)
                .padding([10, 14])
                .on_press_maybe(
                    (running || pending)
                        .then_some(Message::TaskAction(TaskMenuAction::Cancel(task.code.clone()))),
                ),
            button(text("继续任务").size(12))
                .style(outline_button_style)
                .padding([10, 14])
                .on_press_maybe(
                    can_continue.then_some(Message::TaskAction(TaskMenuAction::Continue(task.code.clone()))),
                ),
            button(text("重新下载").size(12))
                .style(outline_button_style)
                .padding([10, 14])
                .on_press_maybe(
                    can_retry.then_some(Message::TaskAction(TaskMenuAction::Retry(task.code.clone()))),
                ),
            button(text("删除任务").size(12))
                .style(danger_button_style)
                .padding([10, 14])
                .on_press_maybe(
                    (!running && !pending)
                        .then_some(Message::TaskAction(TaskMenuAction::Delete(task.code.clone()))),
                ),
        ]
        .spacing(10)
        .align_y(Vertical::Center)
        .into();

        let mut body = column![
            row![
                column![
                    text(task.display_name()).size(24).color(rgb(22, 27, 35)),
                    text(if task.title.is_some() {
                        format!("番号：{}", task.code)
                    } else {
                        "尚未获取到网站标题".to_owned()
                    })
                    .size(12)
                    .color(rgb(118, 126, 143)),
                ]
                .spacing(6)
                .width(Length::Fill),
                self.view_status_badge(task.status.label(), task.status.color()),
            ]
            .spacing(12)
            .align_y(Vertical::Center),
            row![
                self.view_chip("番号", &task.code, rgb(126, 86, 214)),
                self.view_chip("阶段", &task.stage_label, rgb(42, 97, 255)),
                self.view_chip("进度", &task.progress_text(), rgb(31, 141, 86)),
            ]
            .spacing(8),
            self.view_block_progress(
                task.progress(),
                task.progress_text(),
                task.status.color(),
                26,
            ),
            text(&task.detail).size(13).color(rgb(108, 116, 133)),
            text(
                task.output_path
                    .as_ref()
                    .map(|path| format!("输出：{}", path.display()))
                    .unwrap_or_else(|| format!("目录：{}", task.workspace_dir.display())),
            )
            .size(12)
            .color(rgb(93, 101, 118)),
            actions,
        ]
        .spacing(12);

        if let Some(error) = &task.error {
            body = body.push(
                container(text(error).size(12).color(rgb(177, 63, 63)))
                    .padding([12, 14])
                    .style(|_| tinted_surface_style(rgba(214, 76, 76, 0.07), rgba(214, 76, 76, 0.18))),
            );
        }

        card(body).style(|_| card_style()).padding([20, 20]).into()
    }

    #[allow(dead_code)]
    fn view_tasks_section(&self) -> Element<'_, Message> {
        let header = row![
            column![
                text("任务列表").size(20).color(rgb(27, 32, 41)),
                text("左键选中任务，右键展开操作条。")
                    .size(12)
                    .color(rgb(106, 114, 132)),
            ]
            .spacing(6)
            .width(Length::Fill),
            button(text("清除已完成").size(12))
                .style(outline_button_style)
                .padding([10, 14])
                .on_press(Message::ClearFinished),
        ]
        .align_y(Vertical::Center)
        .spacing(12);

        if self.tasks.is_empty() {
            return card(
                column![
                    header,
                    self.empty_state("还没有任务", "在上方输入一个或多个番号并开始下载后，这里会显示任务列表。"),
                ]
                .spacing(16),
            )
            .style(|_| card_style())
            .padding([20, 20])
            .into();
        }

        let mut list = Column::new().spacing(12).push(header);
        for task in &self.tasks {
            list = list.push(self.view_task_card(task));
        }

        card(list).style(|_| card_style()).padding([20, 20]).into()
    }

    #[allow(dead_code)]
    fn view_task_card(&self, task: &DownloadTaskView) -> Element<'_, Message> {
        let selected = self.selected_task.as_deref() == Some(task.code.as_str());
        let action_open = self.action_task.as_deref() == Some(task.code.as_str());
        let display_name = task.display_name().to_owned();
        let detail = task.detail.clone();
        let code = task.code.clone();
        let stage_label = task.stage_label.clone();
        let progress_text = task.progress_text();
        let title_present = task.title.is_some();
        let total_segments = task.total_segments;
        let completed_segments = task.completed_segments;
        let output_or_workspace = task
            .output_path
            .as_ref()
            .map(|path| format!("输出：{}", path.display()))
            .unwrap_or_else(|| format!("目录：{}", task.workspace_dir.display()));

        let mut body = column![
            row![
                column![
                    row![
                        text(display_name).size(18).color(rgb(22, 27, 35)),
                        if selected {
                            self.view_status_badge("已选中", rgb(42, 97, 255))
                        } else {
                            empty_space()
                        },
                    ]
                    .spacing(8)
                    .align_y(Vertical::Center),
                    if title_present {
                        text(format!("番号：{code}"))
                            .size(12)
                            .color(rgb(118, 126, 143))
                            .into()
                    } else {
                        empty_space()
                    },
                    text(detail).size(13).color(rgb(107, 115, 133)),
                ]
                .spacing(6)
                .width(Length::Fill),
                self.view_status_badge(task.status.label(), task.status.color()),
            ]
            .spacing(12)
            .align_y(Vertical::Center),
            row![
                self.view_chip("番号", &code, rgb(126, 86, 214)),
                self.view_chip("阶段", &stage_label, rgb(42, 97, 255)),
                self.view_chip("进度", &progress_text, rgb(31, 141, 86)),
            ]
            .spacing(8),
            if total_segments > 0 {
                row![self.view_chip(
                    "分片",
                    &format!("{completed_segments}/{total_segments}"),
                    rgb(126, 86, 214),
                )]
                .into()
            } else {
                empty_space()
            },
            self.view_block_progress(
                task.progress(),
                progress_text.clone(),
                task.status.color(),
                24,
            ),
            text(output_or_workspace)
            .size(12)
            .color(rgb(92, 100, 118)),
        ]
        .spacing(12);

        if let Some(error) = task.error.clone() {
            body = body.push(
                container(text(error).size(12).color(rgb(177, 63, 63)))
                    .padding([10, 12])
                    .style(|_| tinted_surface_style(rgba(214, 76, 76, 0.07), rgba(214, 76, 76, 0.16))),
            );
        }

        if action_open {
            body = body.push(self.view_task_actions(task));
        }

        let card_surface = container(body)
            .padding([18, 18])
            .style(move |_| task_card_style(selected));

        mouse_area(card_surface)
            .interaction(mouse::Interaction::Pointer)
            .on_press(Message::SelectTask(task.code.clone()))
            .on_right_press(Message::OpenTaskActions(task.code.clone()))
            .into()
    }

    #[allow(dead_code)]
    fn view_task_actions(&self, task: &DownloadTaskView) -> Element<'_, Message> {
        let running = self.is_task_running(&task.code);
        let pending = self.is_task_pending(&task.code);
        let can_continue = !running
            && !pending
            && matches!(task.status, TaskStatus::Failed | TaskStatus::Canceled);
        let can_retry = !running
            && !pending
            && matches!(
                task.status,
                TaskStatus::Finished | TaskStatus::Skipped | TaskStatus::Failed | TaskStatus::Canceled
            );

        container(
            row![
                button(text("取消").size(12))
                    .style(ghost_button_style)
                    .padding([9, 12])
                    .on_press_maybe(
                        (running || pending)
                            .then_some(Message::TaskAction(TaskMenuAction::Cancel(task.code.clone()))),
                    ),
                button(text("继续").size(12))
                    .style(outline_button_style)
                    .padding([9, 12])
                    .on_press_maybe(
                        can_continue.then_some(Message::TaskAction(TaskMenuAction::Continue(task.code.clone()))),
                    ),
                button(text("重试").size(12))
                    .style(outline_button_style)
                    .padding([9, 12])
                    .on_press_maybe(
                        can_retry.then_some(Message::TaskAction(TaskMenuAction::Retry(task.code.clone()))),
                    ),
                button(text("删除").size(12))
                    .style(danger_button_style)
                    .padding([9, 12])
                    .on_press_maybe(
                        (!running && !pending)
                            .then_some(Message::TaskAction(TaskMenuAction::Delete(task.code.clone()))),
                    ),
            ]
            .spacing(8),
        )
        .padding([12, 12])
        .style(|_| tinted_surface_style(rgba(42, 97, 255, 0.05), rgba(42, 97, 255, 0.14)))
        .into()
    }

    #[allow(dead_code)]
    fn view_history_page(&self) -> Element<'_, Message> {
        let selected_count = self.selected_history.len();

        let header = row![
            column![
                text("历史记录").size(20).color(rgb(27, 32, 41)),
                text("保留之前下载过的完成、失败、跳过或取消记录。")
                    .size(12)
                    .color(rgb(106, 114, 132)),
            ]
            .spacing(6)
            .width(Length::Fill),
            button(text(format!("清除选中 ({selected_count})")).size(12))
                .style(outline_button_style)
                .padding([10, 14])
                .on_press_maybe(
                    (selected_count > 0).then_some(Message::ClearSelectedHistory),
                ),
            button(text("清空全部").size(12))
                .style(danger_button_style)
                .padding([10, 14])
                .on_press_maybe((!self.history.is_empty()).then_some(Message::ClearAllHistory)),
        ]
        .align_y(Vertical::Center)
        .spacing(10);

        if self.history.is_empty() {
            return scrollable(
                card(
                    column![
                        header,
                        self.empty_state(
                            "还没有历史记录",
                            "任务进入终态后会自动出现在这里，支持一键清空和选择性删除。",
                        ),
                    ]
                    .spacing(16),
                )
                .style(|_| card_style())
                .padding([20, 20]),
            )
            .height(Length::Fill)
            .into();
        }

        let mut list = Column::new()
            .spacing(12)
            .push(header)
            .push(
                container(
                    row![
                        self.view_chip("总记录", &self.history.len().to_string(), rgb(42, 97, 255)),
                        self.view_chip("已选中", &selected_count.to_string(), rgb(126, 86, 214)),
                    ]
                    .spacing(8),
                )
                .padding([4, 0]),
            );

        for entry in &self.history {
            list = list.push(self.view_history_card(entry));
        }

        scrollable(card(list).style(|_| card_style()).padding([20, 20]))
            .height(Length::Fill)
            .into()
    }

    #[allow(dead_code)]
    fn view_history_card(&self, entry: &HistoryEntry) -> Element<'_, Message> {
        let selected = self.selected_history.contains(&entry.id);
        let select_label = if selected { "已选" } else { "选择" };
        let select_message = Message::ToggleHistorySelection(entry.id.clone(), !selected);
        let delete_message = Message::RemoveHistoryEntry(entry.id.clone());
        let display_name = entry.display_name().to_owned();
        let code = entry.code.clone();
        let detail = entry.detail.clone();
        let stage_label = entry.stage_label.clone();
        let location_text = entry.location_text();
        let title_present = entry.title.is_some();

        container(
            column![
                row![
                    column![
                        text(display_name).size(18).color(rgb(22, 27, 35)),
                        if title_present {
                            text(format!("番号：{code}"))
                                .size(12)
                                .color(rgb(118, 126, 143))
                                .into()
                        } else {
                            empty_space()
                        },
                        text(detail).size(13).color(rgb(107, 115, 133)),
                    ]
                    .spacing(6)
                    .width(Length::Fill),
                    self.view_status_badge(entry.status.label(), entry.status.color()),
                ]
                .spacing(12)
                .align_y(Vertical::Center),
                row![
                    self.view_chip("番号", &code, rgb(126, 86, 214)),
                    self.view_chip("阶段", &stage_label, rgb(42, 97, 255)),
                ]
                .spacing(8),
                text(location_text)
                    .size(12)
                    .color(rgb(92, 100, 118)),
                row![
                    button(text(select_label).size(12))
                        .style(if selected {
                            outline_button_style
                        } else {
                            ghost_button_style
                        })
                        .padding([9, 12])
                        .on_press(select_message),
                    button(text("删除记录").size(12))
                        .style(danger_button_style)
                        .padding([9, 12])
                        .on_press(delete_message),
                ]
                .spacing(8),
            ]
            .spacing(12),
        )
        .padding([18, 18])
        .style(move |_| task_card_style(selected))
        .into()
    }

    fn view_filter_button(
        &self,
        label: &str,
        selected: bool,
        message: Message,
    ) -> Element<'_, Message> {
        let label = label.to_owned();

        button(text(label).size(12))
            .style(if selected {
                outline_button_style
            } else {
                ghost_button_style
            })
            .padding([8, 12])
            .on_press(message)
            .into()
    }

    fn view_tasks_section_enhanced(&self) -> Element<'_, Message> {
        let visible_tasks = self
            .tasks
            .iter()
            .filter(|task| self.matches_task_filters(task))
            .collect::<Vec<_>>();
        let selected_count = self.selected_tasks.len();
        let visible_selected = visible_tasks
            .iter()
            .filter(|task| self.selected_tasks.contains(&task.code))
            .count();

        let mut filter_row = Row::new().spacing(8).align_y(Vertical::Center);
        for filter in StatusFilter::ALL {
            filter_row = filter_row.push(self.view_filter_button(
                filter.label(),
                self.task_status_filter == filter,
                Message::SelectTaskStatusFilter(filter),
            ));
        }

        let header = row![
            column![
                text("任务列表").size(20).color(rgb(27, 32, 41)),
                text("支持搜索、筛选、多选和批量操作。")
                    .size(12)
                    .color(rgb(106, 114, 132)),
            ]
            .spacing(6)
            .width(Length::Fill),
            button(text("清除已完成").size(12))
                .style(outline_button_style)
                .padding([10, 14])
                .on_press(Message::ClearFinished),
        ]
        .align_y(Vertical::Center)
        .spacing(12);

        let controls = column![
            row![
                text_input("搜索番号、标题或详情", &self.task_search)
                    .on_input(Message::UpdateTaskSearch)
                    .padding([10, 12])
                    .size(13),
                self.view_chip(
                    "显示",
                    &format!("{}/{}", visible_tasks.len(), self.tasks.len()),
                    rgb(42, 97, 255),
                ),
                self.view_chip(
                    "已选",
                    &format!("{visible_selected}/{selected_count}"),
                    rgb(126, 86, 214),
                ),
            ]
            .spacing(10)
            .align_y(Vertical::Center),
            filter_row,
        ]
        .spacing(12);

        let batch_toolbar: Element<'_, Message> = if selected_count > 0 {
            container(
                row![
                    text(format!("已选中 {selected_count} 个任务"))
                        .size(13)
                        .color(rgb(92, 100, 118))
                        .width(Length::Fill),
                    button(text("全选当前结果").size(12))
                        .style(outline_button_style)
                        .padding([9, 12])
                        .on_press(Message::SelectAllVisibleTasks),
                    button(text("清空选择").size(12))
                        .style(ghost_button_style)
                        .padding([9, 12])
                        .on_press(Message::ClearTaskSelection),
                    button(text("批量取消").size(12))
                        .style(ghost_button_style)
                        .padding([9, 12])
                        .on_press(Message::ApplyBatchTaskAction(BatchTaskAction::Cancel)),
                    button(text("批量继续").size(12))
                        .style(outline_button_style)
                        .padding([9, 12])
                        .on_press(Message::ApplyBatchTaskAction(BatchTaskAction::Continue)),
                    button(text("批量重试").size(12))
                        .style(outline_button_style)
                        .padding([9, 12])
                        .on_press(Message::ApplyBatchTaskAction(BatchTaskAction::Retry)),
                    button(text("批量删除").size(12))
                        .style(danger_button_style)
                        .padding([9, 12])
                        .on_press(Message::ApplyBatchTaskAction(BatchTaskAction::Delete)),
                ]
                .spacing(8)
                .align_y(Vertical::Center),
            )
            .padding([12, 12])
            .style(|_| tinted_surface_style(rgba(42, 97, 255, 0.05), rgba(42, 97, 255, 0.16)))
            .into()
        } else {
            row![
                button(text("全选当前结果").size(12))
                    .style(outline_button_style)
                    .padding([9, 12])
                    .on_press(Message::SelectAllVisibleTasks),
                button(text("清空选择").size(12))
                    .style(ghost_button_style)
                    .padding([9, 12])
                    .on_press(Message::ClearTaskSelection),
            ]
            .spacing(8)
            .into()
        };

        if self.tasks.is_empty() {
            return card(
                column![
                    header,
                    controls,
                    batch_toolbar,
                    self.empty_state("还没有任务", "在下载页输入番号并开始后，这里会显示当前任务。"),
                ]
                .spacing(16),
            )
            .style(|_| card_style())
            .padding([20, 20])
            .into();
        }

        if visible_tasks.is_empty() {
            return card(
                column![
                    header,
                    controls,
                    batch_toolbar,
                    self.empty_state("没有匹配结果", "试试清空搜索词，或者切换状态筛选。"),
                ]
                .spacing(16),
            )
            .style(|_| card_style())
            .padding([20, 20])
            .into();
        }

        let mut list = Column::new()
            .spacing(12)
            .push(header)
            .push(controls)
            .push(batch_toolbar);
        for task in visible_tasks {
            list = list.push(self.view_task_card_enhanced(task));
        }

        card(list).style(|_| card_style()).padding([20, 20]).into()
    }

    fn view_task_card_enhanced(&self, task: &DownloadTaskView) -> Element<'_, Message> {
        let selected = self.selected_task.as_deref() == Some(task.code.as_str());
        let checked = self.selected_tasks.contains(&task.code);
        let action_open = self.action_task.as_deref() == Some(task.code.as_str());
        let display_name = task.display_name().to_owned();
        let detail = task.detail.clone();
        let code = task.code.clone();
        let stage_label = task.stage_label.clone();
        let progress_text = task.progress_text();
        let title_present = task.title.is_some();
        let total_segments = task.total_segments;
        let completed_segments = task.completed_segments;
        let output_or_workspace = task
            .output_path
            .as_ref()
            .map(|path| format!("输出：{}", path.display()))
            .unwrap_or_else(|| format!("目录：{}", task.workspace_dir.display()));
        let toggle_code = code.clone();
        let select_code = code.clone();
        let open_dir_code = code.clone();
        let action_code = code.clone();

        let mut body = column![
            row![
                checkbox(checked)
                    .label("")
                    .on_toggle(move |value| Message::ToggleTaskSelection(toggle_code.clone(), value)),
                column![
                    row![
                        text(display_name).size(18).color(rgb(22, 27, 35)),
                        if selected {
                            self.view_status_badge("已选中", rgb(42, 97, 255))
                        } else {
                            empty_space()
                        },
                    ]
                    .spacing(8)
                    .align_y(Vertical::Center),
                    if title_present {
                        text(format!("番号：{code}"))
                            .size(12)
                            .color(rgb(118, 126, 143))
                            .into()
                    } else {
                        empty_space()
                    },
                    text(detail).size(13).color(rgb(107, 115, 133)),
                ]
                .spacing(6)
                .width(Length::Fill),
                button(text("打开目录").size(12))
                    .style(outline_button_style)
                    .padding([8, 12])
                    .on_press(Message::OpenTaskDirectory(open_dir_code)),
                self.view_status_badge(task.status.label(), task.status.color()),
            ]
            .spacing(12)
            .align_y(Vertical::Center),
            row![
                self.view_chip("番号", &code, rgb(126, 86, 214)),
                self.view_chip("阶段", &stage_label, rgb(42, 97, 255)),
                self.view_chip("进度", &progress_text, rgb(31, 141, 86)),
            ]
            .spacing(8),
            if total_segments > 0 {
                row![self.view_chip(
                    "分片",
                    &format!("{completed_segments}/{total_segments}"),
                    rgb(126, 86, 214),
                )]
                .into()
            } else {
                empty_space()
            },
            self.view_block_progress(task.progress(), progress_text.clone(), task.status.color(), 24),
            text(output_or_workspace).size(12).color(rgb(92, 100, 118)),
        ]
        .spacing(12);

        if let Some(error) = task.error.clone() {
            body = body.push(
                container(text(error).size(12).color(rgb(177, 63, 63)))
                    .padding([10, 12])
                    .style(|_| tinted_surface_style(rgba(214, 76, 76, 0.07), rgba(214, 76, 76, 0.16))),
            );
        }

        if action_open {
            body = body.push(self.view_task_actions_enhanced(task));
        }

        let card_surface = container(body)
            .padding([18, 18])
            .style(move |_| task_card_style(selected || checked));

        mouse_area(card_surface)
            .interaction(mouse::Interaction::Pointer)
            .on_press(Message::SelectTask(select_code))
            .on_right_press(Message::OpenTaskActions(action_code))
            .into()
    }

    fn view_task_actions_enhanced(&self, task: &DownloadTaskView) -> Element<'_, Message> {
        let running = self.is_task_running(&task.code);
        let pending = self.is_task_pending(&task.code);
        let can_continue = !running
            && !pending
            && matches!(task.status, TaskStatus::Failed | TaskStatus::Canceled);
        let can_retry = !running
            && !pending
            && matches!(
                task.status,
                TaskStatus::Finished | TaskStatus::Skipped | TaskStatus::Failed | TaskStatus::Canceled
            );

        container(
            row![
                button(text("打开目录").size(12))
                    .style(outline_button_style)
                    .padding([9, 12])
                    .on_press(Message::OpenTaskDirectory(task.code.clone())),
                button(text("取消").size(12))
                    .style(ghost_button_style)
                    .padding([9, 12])
                    .on_press_maybe(
                        (running || pending)
                            .then_some(Message::TaskAction(TaskMenuAction::Cancel(task.code.clone()))),
                    ),
                button(text("继续").size(12))
                    .style(outline_button_style)
                    .padding([9, 12])
                    .on_press_maybe(
                        can_continue.then_some(Message::TaskAction(TaskMenuAction::Continue(task.code.clone()))),
                    ),
                button(text("重试").size(12))
                    .style(outline_button_style)
                    .padding([9, 12])
                    .on_press_maybe(
                        can_retry.then_some(Message::TaskAction(TaskMenuAction::Retry(task.code.clone()))),
                    ),
                button(text("删除").size(12))
                    .style(danger_button_style)
                    .padding([9, 12])
                    .on_press_maybe(
                        (!running && !pending)
                            .then_some(Message::TaskAction(TaskMenuAction::Delete(task.code.clone()))),
                    ),
            ]
            .spacing(8),
        )
        .padding([12, 12])
        .style(|_| tinted_surface_style(rgba(42, 97, 255, 0.05), rgba(42, 97, 255, 0.14)))
        .into()
    }

    fn view_history_page_enhanced(&self) -> Element<'_, Message> {
        let visible_entries = self
            .history
            .iter()
            .filter(|entry| self.matches_history_filters(entry))
            .collect::<Vec<_>>();
        let selected_count = self.selected_history.len();
        let visible_selected = visible_entries
            .iter()
            .filter(|entry| self.selected_history.contains(&entry.id))
            .count();

        let mut filter_row = Row::new().spacing(8).align_y(Vertical::Center);
        for filter in StatusFilter::ALL {
            filter_row = filter_row.push(self.view_filter_button(
                filter.label(),
                self.history_status_filter == filter,
                Message::SelectHistoryStatusFilter(filter),
            ));
        }

        let header = row![
            column![
                text("历史记录").size(20).color(rgb(27, 32, 41)),
                text("支持搜索、筛选、目录打开和重新下载。")
                    .size(12)
                    .color(rgb(106, 114, 132)),
            ]
            .spacing(6)
            .width(Length::Fill),
            button(text("清除选中记录").size(12))
                .style(outline_button_style)
                .padding([10, 14])
                .on_press_maybe((selected_count > 0).then_some(Message::ClearSelectedHistory)),
            button(text("清空全部").size(12))
                .style(danger_button_style)
                .padding([10, 14])
                .on_press_maybe((!self.history.is_empty()).then_some(Message::ClearAllHistory)),
        ]
        .align_y(Vertical::Center)
        .spacing(10);

        let controls = column![
            row![
                text_input("搜索番号、标题或详情", &self.history_search)
                    .on_input(Message::UpdateHistorySearch)
                    .padding([10, 12])
                    .size(13),
                self.view_chip(
                    "显示",
                    &format!("{}/{}", visible_entries.len(), self.history.len()),
                    rgb(42, 97, 255),
                ),
                self.view_chip(
                    "已选",
                    &format!("{visible_selected}/{selected_count}"),
                    rgb(126, 86, 214),
                ),
            ]
            .spacing(10)
            .align_y(Vertical::Center),
            filter_row,
            row![
                button(text("全选当前结果").size(12))
                    .style(outline_button_style)
                    .padding([9, 12])
                    .on_press(Message::SelectAllVisibleHistory),
                button(text("清空选择").size(12))
                    .style(ghost_button_style)
                    .padding([9, 12])
                    .on_press(Message::ClearHistorySelection),
            ]
            .spacing(8),
        ]
        .spacing(12);

        if self.history.is_empty() {
            return scrollable(
                card(
                    column![
                        header,
                        controls,
                        self.empty_state(
                            "还没有历史记录",
                            "任务进入终态后会自动出现在这里，支持选择性删除和重新下载。",
                        ),
                    ]
                    .spacing(16),
                )
                .style(|_| card_style())
                .padding([20, 20]),
            )
            .height(Length::Fill)
            .into();
        }

        if visible_entries.is_empty() {
            return scrollable(
                card(
                    column![
                        header,
                        controls,
                        self.empty_state("没有匹配结果", "试试清空搜索词，或者切换状态筛选。"),
                    ]
                    .spacing(16),
                )
                .style(|_| card_style())
                .padding([20, 20]),
            )
            .height(Length::Fill)
            .into();
        }

        let mut list = Column::new()
            .spacing(12)
            .push(header)
            .push(controls);
        for entry in visible_entries {
            list = list.push(self.view_history_card_enhanced(entry));
        }

        scrollable(card(list).style(|_| card_style()).padding([20, 20]))
            .height(Length::Fill)
            .into()
    }

    fn view_history_card_enhanced(&self, entry: &HistoryEntry) -> Element<'_, Message> {
        let selected = self.selected_history.contains(&entry.id);
        let action_open = self.action_history.as_deref() == Some(entry.id.as_str());
        let display_name = entry.display_name().to_owned();
        let code = entry.code.clone();
        let detail = entry.detail.clone();
        let stage_label = entry.stage_label.clone();
        let location_text = entry.location_text();
        let title_present = entry.title.is_some();
        let entry_id = entry.id.clone();
        let toggle_id = entry_id.clone();
        let open_dir_id = entry_id.clone();
        let delete_id = entry_id.clone();
        let action_id = entry_id.clone();

        let mut body = column![
            row![
                checkbox(selected)
                    .label("")
                    .on_toggle(move |value| Message::ToggleHistorySelection(toggle_id.clone(), value)),
                column![
                    text(display_name).size(18).color(rgb(22, 27, 35)),
                    if title_present {
                        text(format!("番号：{code}"))
                            .size(12)
                            .color(rgb(118, 126, 143))
                            .into()
                    } else {
                        empty_space()
                    },
                    text(detail).size(13).color(rgb(107, 115, 133)),
                ]
                .spacing(6)
                .width(Length::Fill),
                self.view_status_badge(entry.status.label(), entry.status.color()),
            ]
            .spacing(12)
            .align_y(Vertical::Center),
            row![
                self.view_chip("番号", &code, rgb(126, 86, 214)),
                self.view_chip("阶段", &stage_label, rgb(42, 97, 255)),
            ]
            .spacing(8),
            text(location_text).size(12).color(rgb(92, 100, 118)),
            row![
                button(text("打开目录").size(12))
                    .style(outline_button_style)
                    .padding([9, 12])
                    .on_press(Message::OpenHistoryDirectory(open_dir_id)),
                button(text("重新下载").size(12))
                    .style(outline_button_style)
                    .padding([9, 12])
                    .on_press(Message::OpenHistoryActions(action_id)),
                button(text("删除记录").size(12))
                    .style(danger_button_style)
                    .padding([9, 12])
                    .on_press(Message::RemoveHistoryEntry(delete_id)),
            ]
            .spacing(8),
        ]
        .spacing(12);

        if action_open {
            body = body.push(
                container(
                    row![
                        text("重新下载：").size(12).color(rgb(92, 100, 118)),
                        button(text("直接加入队列").size(12))
                            .style(outline_button_style)
                            .padding([9, 12])
                            .on_press(Message::QueueHistoryDownload(entry.code.clone())),
                        button(text("回填到下载页").size(12))
                            .style(ghost_button_style)
                            .padding([9, 12])
                            .on_press(Message::FillCodeFromHistory(entry.code.clone())),
                    ]
                    .spacing(8)
                    .align_y(Vertical::Center),
                )
                .padding([12, 12])
                .style(|_| tinted_surface_style(rgba(42, 97, 255, 0.05), rgba(42, 97, 255, 0.14))),
            );
        }

        container(body)
            .padding([18, 18])
            .style(move |_| task_card_style(selected))
            .into()
    }

    fn view_activity_page(&self) -> Element<'_, Message> {
        if self.activity.is_empty() {
            return scrollable(
                card(self.empty_state(
                    "还没有活动记录",
                    "开始一批下载任务后，这里会显示进度事件和状态变化。",
                ))
                .style(|_| card_style())
                .padding([24, 24]),
            )
            .height(Length::Fill)
            .into();
        }

        let mut events = Column::new().spacing(10);
        for line in self.activity.iter().rev() {
            events = events.push(
                container(text(line).size(13).color(rgb(86, 94, 111)))
                    .padding([12, 14])
                    .style(|_| subtle_card_style()),
            );
        }

        scrollable(
            card(
                column![
                    row![
                        text("最近事件").size(20).color(rgb(27, 32, 41)).width(Length::Fill),
                        button(text("清空日志").size(12))
                            .style(outline_button_style)
                            .padding([10, 14])
                            .on_press(Message::ClearActivity),
                    ]
                    .align_y(Vertical::Center),
                    events,
                ]
                .spacing(14),
            )
            .style(|_| card_style())
            .padding([20, 20]),
        )
        .height(Length::Fill)
        .into()
    }

    fn view_settings_page(&self) -> Element<'_, Message> {
        let app = self;

        responsive(move |size| {
            let download = app.view_download_settings_card();
            let performance = app.view_performance_settings_card();
            let notifications = app.view_notification_settings_card();
            let codec = app.view_codec_settings_card();
            let persistence = app.view_persistence_card();

            let content: Element<'_, Message> = if size.width > 1160.0 {
                row![
                    container(column![download, codec].spacing(16)).width(Length::Fill),
                    container(column![performance, notifications, persistence].spacing(16))
                        .width(Length::Fill),
                ]
                .spacing(16)
                .into()
            } else {
                column![download, performance, notifications, codec, persistence]
                    .spacing(16)
                    .into()
            };

            scrollable(content).height(Length::Fill).into()
        })
        .into()
    }

    fn view_download_settings_card(&self) -> Element<'_, Message> {
        card(
            column![
                text("下载设置").size(20).color(rgb(27, 32, 41)),
                self.view_text_setting_row(
                    "输出目录",
                    "例如：D:\\Videos",
                    &self.settings.output_root,
                    TextField::OutputRoot,
                ),
                row![
                    container(text("")).width(Length::Fill),
                    button(text("选择文件夹").size(12))
                        .style(outline_button_style)
                        .padding([10, 14])
                        .on_press(Message::BrowseOutputRoot),
                ]
                .align_y(Vertical::Center),
                self.view_text_setting_row(
                    "页面地址模板",
                    "https://jable.tv/videos/{code}/",
                    &self.settings.page_url_template,
                    TextField::PageUrlTemplate,
                ),
                self.view_text_setting_row(
                    "ffmpeg 路径",
                    "ffmpeg",
                    &self.settings.ffmpeg_bin,
                    TextField::FfmpegBin,
                ),
                row![
                    checkbox(self.settings.overwrite)
                        .label("覆盖已存在的文件")
                        .on_toggle(|value| Message::ToggleField(ToggleField::Overwrite, value)),
                    checkbox(self.settings.keep_intermediate)
                        .label("保留中间文件")
                        .on_toggle(|value| Message::ToggleField(ToggleField::KeepIntermediate, value)),
                ]
                .spacing(12),
            ]
            .spacing(14),
        )
        .style(|_| card_style())
        .padding([20, 20])
        .into()
    }

    fn view_codec_settings_card(&self) -> Element<'_, Message> {
        card(
            column![
                text("转码设置").size(20).color(rgb(27, 32, 41)),
                self.view_text_setting_row(
                    "视频编码",
                    "copy / h264_nvenc",
                    &self.settings.video_codec,
                    TextField::VideoCodec,
                ),
                self.view_text_setting_row(
                    "音频编码",
                    "copy",
                    &self.settings.audio_codec,
                    TextField::AudioCodec,
                ),
                self.view_text_setting_row(
                    "视频码率",
                    "留空表示不强制设置",
                    &self.settings.video_bitrate,
                    TextField::VideoBitrate,
                ),
                self.view_text_setting_row(
                    "ffmpeg 线程数",
                    "留空使用默认",
                    &self.settings.ffmpeg_threads,
                    TextField::FfmpegThreads,
                ),
            ]
            .spacing(14),
        )
        .style(|_| card_style())
        .padding([20, 20])
        .into()
    }

    fn view_performance_settings_card(&self) -> Element<'_, Message> {
        card(
            column![
                text("性能").size(20).color(rgb(27, 32, 41)),
                self.view_slider_setting_row(
                    "视频并发",
                    self.settings.video_concurrency as u16,
                    1..=MAX_VIDEO_CONCURRENCY as u16,
                    SliderField::VideoConcurrency,
                ),
                self.view_slider_setting_row(
                    "分片并发",
                    self.settings.segment_concurrency as u16,
                    1..=MAX_SEGMENT_CONCURRENCY as u16,
                    SliderField::SegmentConcurrency,
                ),
                self.view_slider_setting_row(
                    "重试次数",
                    self.settings.request_retries as u16,
                    1..=10,
                    SliderField::RequestRetries,
                ),
                self.view_slider_setting_row(
                    "超时（秒）",
                    self.settings.timeout_seconds as u16,
                    45..=120,
                    SliderField::TimeoutSeconds,
                ),
            ]
            .spacing(14),
        )
        .style(|_| card_style())
        .padding([20, 20])
        .into()
    }

    fn view_notification_settings_card(&self) -> Element<'_, Message> {
        card(
            column![
                text("通知").size(20).color(rgb(27, 32, 41)),
                text("任务完成或失败时，在界面顶部显示提醒。")
                    .size(13)
                    .color(rgb(98, 106, 124)),
                checkbox(self.settings.notify_on_task_finished)
                    .label("任务完成时提醒")
                    .on_toggle(|value| {
                        Message::ToggleField(ToggleField::NotifyOnTaskFinished, value)
                    }),
                checkbox(self.settings.notify_on_task_failed)
                    .label("任务失败时提醒")
                    .on_toggle(|value| {
                        Message::ToggleField(ToggleField::NotifyOnTaskFailed, value)
                    }),
            ]
            .spacing(14),
        )
        .style(|_| card_style())
        .padding([20, 20])
        .into()
    }

    fn view_persistence_card(&self) -> Element<'_, Message> {
        let path = settings_path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "不可用".to_owned());

        card(
            column![
                row![
                    text("持久化").size(20).color(rgb(27, 32, 41)).width(Length::Fill),
                    button(text("立即保存").size(12))
                        .style(outline_button_style)
                        .padding([10, 14])
                        .on_press(Message::SaveSettings),
                ]
                .align_y(Vertical::Center),
                text(format!("设置文件：{path}"))
                    .size(13)
                    .color(rgb(98, 106, 124)),
                text("下载队列输入、侧栏折叠状态和转码参数会一并保存。")
                    .size(13)
                    .color(rgb(112, 119, 136)),
            ]
            .spacing(12),
        )
        .style(|_| card_style())
        .padding([20, 20])
        .into()
    }

    fn view_about_page(&self) -> Element<'_, Message> {
        let status = if self.has_active_work() {
            "任务队列运行中"
        } else {
            "空闲"
        };

        let content = column![
            card(
                column![
                    text("JabelTV 桌面版").size(30).color(rgb(22, 27, 35)),
                    text(
                        "桌面端已经从原先的即时绘制界面切换到 iced。布局现在更偏卡片式，层级更清楚，白色基底和克制圆角也更适合长时间挂机下载。"
                    )
                    .size(14)
                    .color(rgb(96, 104, 122)),
                    divider(),
                    self.view_summary_line("主题", "白色为主、轻阴影、低对比边线"),
                    self.view_summary_line("导航", "可折叠左侧菜单"),
                    self.view_summary_line("任务操作", "左键选中，右键展开取消 / 继续 / 重试 / 删除"),
                    self.view_summary_line("运行状态", status),
                    self.view_summary_line("任务数量", &self.tasks.len().to_string()),
                ]
                .spacing(12),
            )
            .style(|_| card_style())
            .padding([22, 22]),
            card(
                column![
                    text("设计说明").size(20).color(rgb(27, 32, 41)),
                    self.view_bullet("界面用更明确的面板分区替代了之前偏工具感的绘制方式。"),
                    self.view_bullet("下载页把输入、批次进度、任务详情和列表拆成更稳定的视觉层次。"),
                    self.view_bullet("侧栏收缩后仍保留导航辨识度，窗口变窄时卡片会自动改为纵向堆叠。"),
                    self.view_bullet("GUI 仍与 CLI 共享下载核心，任务状态和设置行为保持一致。"),
                ]
                .spacing(10),
            )
            .style(|_| card_style())
            .padding([22, 22]),
        ]
        .spacing(16);

        scrollable(content).height(Length::Fill).into()
    }

    fn view_text_setting_row(
        &self,
        label: &'static str,
        placeholder: &'static str,
        value: &str,
        field: TextField,
    ) -> Element<'_, Message> {
        column![
            text(label).size(13).color(rgb(88, 95, 111)),
            text_input(placeholder, value)
                .on_input(move |input| Message::UpdateTextField(field, input))
                .padding(12)
                .style(input_style),
        ]
        .spacing(8)
        .into()
    }

    fn view_slider_setting_row(
        &self,
        label: &'static str,
        value: u16,
        range: std::ops::RangeInclusive<u16>,
        field: SliderField,
    ) -> Element<'_, Message> {
        column![
            row![
                text(label).size(13).color(rgb(88, 95, 111)).width(Length::Fill),
                text(value.to_string()).size(13).color(rgb(59, 66, 80)),
            ]
            .align_y(Vertical::Center),
            slider(range, value, move |next| Message::UpdateSlider(field, next)),
        ]
        .spacing(8)
        .into()
    }

    fn view_stat_line(&self, label: &str, value: usize, color: Color) -> Element<'_, Message> {
        let label = label.to_owned();
        container(
            row![
                text(label).size(13).color(rgb(88, 95, 111)).width(Length::Fill),
                text(value.to_string()).size(17).color(color),
            ]
            .align_y(Vertical::Center),
        )
        .padding([10, 12])
        .style(|_| subtle_card_style())
        .into()
    }

    fn view_summary_line(&self, key: &str, value: &str) -> Element<'_, Message> {
        let key = key.to_owned();
        let value = value.to_owned();
        row![
            text(key).size(13).color(rgb(92, 100, 116)).width(Length::FillPortion(2)),
            text(value)
                .size(13)
                .color(rgb(54, 61, 76))
                .width(Length::FillPortion(5)),
        ]
        .spacing(10)
        .into()
    }

    fn view_chip(&self, label: &str, value: &str, accent: Color) -> Element<'_, Message> {
        let label = label.to_owned();
        let value = value.to_owned();
        container(
            row![
                text(label).size(11).color(rgb(102, 110, 128)),
                text(value).size(12).color(rgb(52, 59, 74)),
            ]
            .spacing(6)
            .align_y(Vertical::Center),
        )
        .padding([6, 10])
        .style(move |_| tinted_surface_style(rgba_from(accent, 0.08), rgba_from(accent, 0.22)))
        .into()
    }

    fn view_status_badge(&self, label: &str, color: Color) -> Element<'_, Message> {
        let label = label.to_owned();
        container(text(label).size(12).color(color))
            .padding([6, 10])
            .style(move |_| rounded_pill_style(rgba_from(color, 0.1), rgba_from(color, 0.22)))
            .into()
    }

    fn view_block_progress(
        &self,
        progress: f32,
        label: String,
        accent: Color,
        blocks: usize,
    ) -> Element<'_, Message> {
        let progress = progress.clamp(0.0, 1.0);
        let blocks = blocks.max(1);
        let filled = ((progress * blocks as f32).round() as usize).min(blocks);

        let mut block_row = Row::new().spacing(4);
        for index in 0..blocks {
            let fill = if index < filled {
                accent
            } else {
                rgb(231, 235, 241)
            };

            block_row = block_row.push(
                container(text(""))
                    .width(Length::Fixed(11.0))
                    .height(Length::Fixed(11.0))
                    .style(move |_| small_block_style(fill)),
            );
        }

        column![
            block_row,
            text(label).size(12).color(rgb(96, 103, 121)),
        ]
        .spacing(8)
        .into()
    }

    fn view_bullet(&self, line: &str) -> Element<'_, Message> {
        let line = line.to_owned();
        row![
            text("•").size(14).color(rgb(42, 97, 255)),
            text(line).size(13).color(rgb(91, 99, 117)).width(Length::Fill),
        ]
        .spacing(8)
        .into()
    }

    fn empty_state(&self, title: &str, body: &str) -> Element<'_, Message> {
        let title = title.to_owned();
        let body = body.to_owned();
        container(
            column![
                text(title).size(22).color(rgb(38, 44, 54)),
                text(body).size(14).color(rgb(96, 104, 122)),
            ]
            .spacing(8)
            .align_x(Horizontal::Center),
        )
        .width(Length::Fill)
        .padding([28, 24])
        .style(|_| subtle_card_style())
        .into()
    }
}

fn parse_codes(raw: &str) -> Vec<String> {
    let tokens = raw
        .split(|ch: char| {
            ch.is_whitespace() || ch == ',' || ch == '，' || ch == ';' || ch == '；'
        })
        .filter(|token| !token.trim().is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    jabeltv::normalize_codes(tokens)
}

fn remove_task_workspace(workspace_dir: &Path) -> Result<()> {
    if workspace_dir.exists() {
        fs::remove_dir_all(workspace_dir)
            .with_context(|| format!("删除目录失败：{}", workspace_dir.display()))?;
    }
    Ok(())
}

fn spawn_task_worker(
    tx: Sender<WorkerMessage>,
    code: String,
    mut config: DownloaderConfig,
    workspace_dir: PathBuf,
    mode: TaskLaunchMode,
    cancel: CancelFlag,
) {
    std::thread::spawn(move || {
        let completion_code = code.clone();
        let completion_tx = tx.clone();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| anyhow!("创建异步运行时失败：{error}"));

        let result = match runtime {
            Ok(runtime) => runtime.block_on(async move {
                if matches!(mode, TaskLaunchMode::Retry) && workspace_dir.exists() {
                    fs::remove_dir_all(&workspace_dir)
                        .with_context(|| format!("删除目录失败：{}", workspace_dir.display()))
                        .map_err(|error| format!("{error:#}"))?;
                }

                if let Some(parent) = workspace_dir.parent() {
                    config.output_root = parent.to_path_buf();
                }

                let progress_tx = tx.clone();
                let progress: ProgressCallback = Arc::new(move |event| {
                    let _ = progress_tx.send(WorkerMessage::Event(event));
                });

                run_video(code.clone(), config, Some(progress), Some(cancel))
                    .await
                    .map_err(|error| format!("{error:#}"))
            }),
            Err(error) => Err(format!("{error:#}")),
        };

        let _ = completion_tx.send(WorkerMessage::TaskCompleted {
            code: completion_code,
            result,
        });
    });
}

fn lerp_f32(start: f32, end: f32, t: f32) -> f32 {
    start + (end - start) * t.clamp(0.0, 1.0)
}

fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba(
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
        a,
    )
}

fn rgba_from(color: Color, a: f32) -> Color {
    Color::from_rgba(color.r, color.g, color.b, a)
}

fn default_shadow() -> Shadow {
    Shadow {
        color: rgba(15, 23, 42, 0.08),
        offset: Vector::new(0.0, 10.0),
        blur_radius: 22.0,
    }
}

fn root_background() -> container::Style {
    container::Style {
        background: Some(Background::Color(rgb(245, 247, 251))),
        ..Default::default()
    }
}

fn sidebar_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(rgb(250, 251, 253))),
        border: Border {
            color: rgba(222, 227, 235, 0.8),
            width: 1.0,
            radius: 20.0.into(),
        },
        shadow: default_shadow(),
        ..Default::default()
    }
}

fn topbar_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::WHITE)),
        border: Border {
            color: rgba(228, 232, 239, 0.9),
            width: 1.0,
            radius: 18.0.into(),
        },
        shadow: default_shadow(),
        ..Default::default()
    }
}

fn card_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::WHITE)),
        border: Border {
            color: rgba(232, 235, 241, 0.95),
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: default_shadow(),
        ..Default::default()
    }
}

fn subtle_card_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(rgb(250, 251, 253))),
        border: Border {
            color: rgba(235, 238, 243, 0.95),
            width: 1.0,
            radius: 14.0.into(),
        },
        ..Default::default()
    }
}

fn task_card_style(selected: bool) -> container::Style {
    container::Style {
        background: Some(Background::Color(if selected {
            rgb(249, 251, 255)
        } else {
            Color::WHITE
        })),
        border: Border {
            color: if selected {
                rgba(196, 211, 255, 0.95)
            } else {
                rgba(232, 235, 241, 0.95)
            },
            width: if selected { 1.5 } else { 1.0 },
            radius: 14.0.into(),
        },
        shadow: Shadow {
            color: rgba(15, 23, 42, if selected { 0.1 } else { 0.05 }),
            offset: Vector::new(0.0, if selected { 12.0 } else { 8.0 }),
            blur_radius: if selected { 26.0 } else { 18.0 },
        },
        ..Default::default()
    }
}

fn tinted_surface_style(fill: Color, border_color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 14.0.into(),
        },
        ..Default::default()
    }
}

fn rounded_pill_style(fill: Color, border_color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

fn small_block_style(fill: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: fill,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    }
}

fn primary_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (fill, border_color, shadow) = match status {
        button::Status::Hovered => (
            rgb(36, 89, 240),
            rgb(36, 89, 240),
            Shadow {
                color: rgba(42, 97, 255, 0.24),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 18.0,
            },
        ),
        button::Status::Pressed => (
            rgb(32, 81, 224),
            rgb(32, 81, 224),
            Shadow::default(),
        ),
        button::Status::Disabled => (
            rgba(42, 97, 255, 0.35),
            rgba(42, 97, 255, 0.25),
            Shadow::default(),
        ),
        _ => (
            rgb(42, 97, 255),
            rgb(42, 97, 255),
            Shadow {
                color: rgba(42, 97, 255, 0.18),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 14.0,
            },
        ),
    };

    button::Style {
        background: Some(Background::Color(fill)),
        text_color: if matches!(status, button::Status::Disabled) {
            rgba(255, 255, 255, 0.82)
        } else {
            Color::WHITE
        },
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow,
        ..Default::default()
    }
}

fn outline_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (fill, border_color, text_color) = match status {
        button::Status::Hovered => (
            rgba(42, 97, 255, 0.06),
            rgba(42, 97, 255, 0.28),
            rgb(42, 97, 255),
        ),
        button::Status::Pressed => (
            rgba(42, 97, 255, 0.1),
            rgba(42, 97, 255, 0.32),
            rgb(42, 97, 255),
        ),
        button::Status::Disabled => (
            rgba(255, 255, 255, 0.6),
            rgba(219, 224, 232, 0.6),
            rgba(108, 116, 134, 0.5),
        ),
        _ => (Color::WHITE, rgba(225, 229, 236, 0.95), rgb(59, 66, 80)),
    };

    button::Style {
        background: Some(Background::Color(fill)),
        text_color,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

fn ghost_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (fill, text_color) = match status {
        button::Status::Hovered => (rgba(42, 97, 255, 0.08), rgb(42, 97, 255)),
        button::Status::Pressed => (rgba(42, 97, 255, 0.12), rgb(42, 97, 255)),
        button::Status::Disabled => (Color::TRANSPARENT, rgba(108, 116, 134, 0.45)),
        _ => (Color::TRANSPARENT, rgb(89, 97, 115)),
    };

    button::Style {
        background: Some(Background::Color(fill)),
        text_color,
        border: Border {
            color: Color::TRANSPARENT,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

fn danger_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (fill, border_color, text_color) = match status {
        button::Status::Hovered => (
            rgba(214, 76, 76, 0.1),
            rgba(214, 76, 76, 0.22),
            rgb(194, 60, 60),
        ),
        button::Status::Pressed => (
            rgba(214, 76, 76, 0.14),
            rgba(214, 76, 76, 0.28),
            rgb(186, 55, 55),
        ),
        button::Status::Disabled => (
            rgba(255, 255, 255, 0.65),
            rgba(231, 211, 211, 0.45),
            rgba(177, 63, 63, 0.45),
        ),
        _ => (
            rgba(214, 76, 76, 0.06),
            rgba(214, 76, 76, 0.18),
            rgb(177, 63, 63),
        ),
    };

    button::Style {
        background: Some(Background::Color(fill)),
        text_color,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

fn sidebar_rail_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(rgba(239, 242, 247, 0.82))),
        border: Border {
            color: rgba(228, 232, 239, 0.9),
            width: 1.0,
            radius: 18.0.into(),
        },
        ..Default::default()
    }
}

fn nav_icon_badge_style(selected: bool) -> container::Style {
    let (fill, border_color) = if selected {
        (rgba(42, 97, 255, 0.1), rgba(42, 97, 255, 0.2))
    } else {
        (rgba(255, 255, 255, 0.85), rgba(225, 229, 236, 0.95))
    };

    container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

fn compact_status_dot_style(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            color: rgba_from(color, 0.2),
            width: 4.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

fn sidebar_toggle_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (fill, border_color, text_color) = match status {
        button::Status::Hovered => (
            rgba(42, 97, 255, 0.08),
            rgba(42, 97, 255, 0.18),
            rgb(42, 97, 255),
        ),
        button::Status::Pressed => (
            rgba(42, 97, 255, 0.12),
            rgba(42, 97, 255, 0.2),
            rgb(42, 97, 255),
        ),
        _ => (Color::WHITE, rgba(225, 229, 236, 0.95), rgb(98, 104, 119)),
    };

    button::Style {
        background: Some(Background::Color(fill)),
        text_color,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

fn sidebar_nav_button_style(
    selected: bool,
    compact: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + Clone + Copy {
    move |_theme, status| {
        if compact {
            let (fill, border_color, shadow) = if selected {
                let fill = match status {
                    button::Status::Hovered => rgba(42, 97, 255, 0.16),
                    button::Status::Pressed => rgba(42, 97, 255, 0.22),
                    _ => rgba(42, 97, 255, 0.12),
                };
                (
                    fill,
                    rgba(42, 97, 255, 0.2),
                    Shadow {
                        color: rgba(42, 97, 255, 0.12),
                        offset: Vector::new(0.0, 4.0),
                        blur_radius: 10.0,
                    },
                )
            } else {
                let fill = match status {
                    button::Status::Hovered => rgba(31, 41, 55, 0.05),
                    button::Status::Pressed => rgba(31, 41, 55, 0.08),
                    _ => Color::TRANSPARENT,
                };
                (fill, Color::TRANSPARENT, Shadow::default())
            };

            button::Style {
                background: Some(Background::Color(fill)),
                text_color: if selected {
                    rgb(42, 97, 255)
                } else {
                    rgb(98, 104, 119)
                },
                border: Border {
                    color: border_color,
                    width: 1.0,
                    radius: 14.0.into(),
                },
                shadow,
                ..Default::default()
            }
        } else if selected {
            let fill = match status {
                button::Status::Hovered => Color::WHITE,
                button::Status::Pressed => rgba(245, 248, 255, 1.0),
                _ => Color::WHITE,
            };

            button::Style {
                background: Some(Background::Color(fill)),
                text_color: rgb(42, 97, 255),
                border: Border {
                    color: rgba(42, 97, 255, 0.12),
                    width: 1.0,
                    radius: 14.0.into(),
                },
                shadow: Shadow {
                    color: rgba(15, 23, 42, 0.06),
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 14.0,
                },
                ..Default::default()
            }
        } else {
            let fill = match status {
                button::Status::Hovered => rgba(255, 255, 255, 0.78),
                button::Status::Pressed => rgba(255, 255, 255, 0.96),
                _ => Color::TRANSPARENT,
            };

            button::Style {
                background: Some(Background::Color(fill)),
                text_color: rgb(58, 64, 77),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 1.0,
                    radius: 14.0.into(),
                },
                shadow: Shadow::default(),
                ..Default::default()
            }
        }
    }
}

fn input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let (border_color, background) = match status {
        text_input::Status::Focused { .. } => (rgba(42, 97, 255, 0.32), Color::WHITE),
        text_input::Status::Hovered => (rgba(42, 97, 255, 0.2), Color::WHITE),
        text_input::Status::Disabled => (rgba(221, 225, 232, 0.5), rgba(248, 249, 251, 0.9)),
        _ => (rgba(225, 229, 236, 0.95), Color::WHITE),
    };

    text_input::Style {
        background: Background::Color(background),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 12.0.into(),
        },
        icon: rgb(124, 132, 148),
        placeholder: rgb(141, 149, 165),
        value: rgb(53, 60, 75),
        selection: rgba(42, 97, 255, 0.22),
    }
}

fn editor_style(_theme: &Theme, status: text_editor::Status) -> text_editor::Style {
    let border_color = match status {
        text_editor::Status::Focused { .. } => rgba(42, 97, 255, 0.32),
        text_editor::Status::Hovered => rgba(42, 97, 255, 0.2),
        text_editor::Status::Disabled => rgba(221, 225, 232, 0.5),
        _ => rgba(225, 229, 236, 0.95),
    };

    text_editor::Style {
        background: Background::Color(Color::WHITE),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 14.0.into(),
        },
        placeholder: rgb(141, 149, 165),
        value: rgb(53, 60, 75),
        selection: rgba(42, 97, 255, 0.18),
    }
}

fn card<'a, MessageT: Clone + 'a>(
    content: impl Into<Element<'a, MessageT>>,
) -> container::Container<'a, MessageT> {
    container(content)
}

fn divider<'a, MessageT: Clone + 'a>() -> Element<'a, MessageT> {
    container(text(""))
        .height(Length::Fixed(1.0))
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(rgba(232, 235, 241, 0.95))),
            ..Default::default()
        })
        .into()
}

fn empty_space<'a, MessageT: Clone + 'a>() -> Element<'a, MessageT> {
    container(text(""))
        .width(Length::Shrink)
        .height(Length::Shrink)
        .into()
}

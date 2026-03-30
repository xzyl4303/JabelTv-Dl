use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use aes::Aes128;
use anyhow::{Context, Result, anyhow, bail};
use cbc::Decryptor;
use cbc::cipher::block_padding::{NoPadding, Pkcs7};
use cbc::cipher::{BlockDecryptMut, KeyIvInit};
use futures::StreamExt;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderValue, ORIGIN, REFERER};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use tokio::fs;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio::time::sleep;

type Aes128CbcDec = Decryptor<Aes128>;

pub type ProgressCallback = Arc<dyn Fn(ProgressEvent) + Send + Sync>;
pub type CancelFlag = Arc<AtomicBool>;
pub const USER_CANCELED_MESSAGE: &str = "canceled by user";

pub fn new_cancel_flag() -> CancelFlag {
    Arc::new(AtomicBool::new(false))
}

pub fn is_user_canceled_error(message: &str) -> bool {
    message.contains(USER_CANCELED_MESSAGE)
}

const MIN_TIMEOUT_SECONDS: u64 = 45;
pub const MAX_VIDEO_CONCURRENCY: usize = 16;
pub const MAX_SEGMENT_CONCURRENCY: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloaderConfig {
    pub output_root: PathBuf,
    pub video_concurrency: usize,
    pub segment_concurrency: usize,
    pub request_retries: usize,
    pub timeout_seconds: u64,
    pub page_url_template: String,
    pub ffmpeg_bin: String,
    pub video_codec: String,
    pub audio_codec: String,
    pub video_bitrate: Option<String>,
    pub ffmpeg_threads: Option<usize>,
    pub overwrite: bool,
    pub keep_intermediate: bool,
}

impl Default for DownloaderConfig {
    fn default() -> Self {
        Self {
            output_root: PathBuf::from("."),
            video_concurrency: default_video_concurrency(),
            segment_concurrency: default_segment_concurrency(),
            request_retries: 3,
            timeout_seconds: 45,
            page_url_template: "https://jable.tv/videos/{code}/".to_owned(),
            ffmpeg_bin: "ffmpeg".to_owned(),
            video_codec: "copy".to_owned(),
            audio_codec: "copy".to_owned(),
            video_bitrate: None,
            ffmpeg_threads: None,
            overwrite: false,
            keep_intermediate: false,
        }
    }
}

impl DownloaderConfig {
    pub fn normalized(&self) -> Self {
        let mut config = self.clone();
        config.video_concurrency = config.video_concurrency.clamp(1, MAX_VIDEO_CONCURRENCY);
        config.segment_concurrency = config.segment_concurrency.clamp(1, MAX_SEGMENT_CONCURRENCY);
        config.request_retries = config.request_retries.max(1);
        config.timeout_seconds = config.timeout_seconds.max(MIN_TIMEOUT_SECONDS);
        config
    }
}

#[derive(Debug, Clone)]
pub enum VideoStage {
    Queued,
    FetchingPage,
    ResolvingPlaylist,
    DownloadingSegments,
    MergingSegments,
    ProcessingMedia,
    Finished,
    Skipped,
    Failed,
}

impl VideoStage {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::FetchingPage => "Fetching page",
            Self::ResolvingPlaylist => "Resolving playlist",
            Self::DownloadingSegments => "Downloading segments",
            Self::MergingSegments => "Merging segments",
            Self::ProcessingMedia => "Processing media",
            Self::Finished => "Finished",
            Self::Skipped => "Skipped",
            Self::Failed => "Failed",
        }
    }
}

#[derive(Debug, Clone)]
pub enum ProgressEvent {
    BatchStarted {
        total: usize,
        video_concurrency: usize,
        segment_concurrency: usize,
    },
    VideoQueued {
        code: String,
    },
    VideoMetadata {
        code: String,
        title: String,
    },
    VideoStage {
        code: String,
        stage: VideoStage,
        detail: String,
    },
    SegmentProgress {
        code: String,
        completed: usize,
        total: usize,
    },
    VideoFinished {
        code: String,
        output: PathBuf,
    },
    VideoFailed {
        code: String,
        error: String,
    },
    BatchFinished {
        succeeded: usize,
        failed: usize,
    },
}

#[derive(Debug, Clone)]
pub struct DownloadSuccess {
    pub code: String,
    pub output_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct DownloadFailure {
    pub code: String,
    pub error: String,
}

#[derive(Debug, Clone, Default)]
pub struct BatchReport {
    pub successes: Vec<DownloadSuccess>,
    pub failures: Vec<DownloadFailure>,
}

impl BatchReport {
    pub fn has_failures(&self) -> bool {
        !self.failures.is_empty()
    }
}

#[derive(Debug, Clone)]
struct MediaPlaylist {
    segments: Vec<SegmentSpec>,
}

#[derive(Debug, Clone)]
struct SegmentSpec {
    index: usize,
    sequence_number: u64,
    url: Url,
    encryption: Option<Encryption>,
}

#[derive(Debug, Clone)]
struct Encryption {
    key_url: Url,
    iv: Option<[u8; 16]>,
}

#[derive(Debug, Default)]
struct KeyCache {
    values: Mutex<HashMap<String, Arc<Vec<u8>>>>,
}

impl KeyCache {
    async fn get_or_fetch(
        &self,
        client: &Client,
        url: &Url,
        retries: usize,
    ) -> Result<Arc<Vec<u8>>> {
        let cache_key = url.as_str().to_owned();

        if let Some(existing) = self.values.lock().await.get(&cache_key).cloned() {
            return Ok(existing);
        }

        let bytes = Arc::new(get_bytes_with_retry(client, url.clone(), retries).await?);
        self.values.lock().await.insert(cache_key, bytes.clone());
        Ok(bytes)
    }
}

pub fn default_video_concurrency() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().min(4).max(1))
        .unwrap_or(2)
}

pub fn default_segment_concurrency() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().clamp(6, 12))
        .unwrap_or(8)
}

pub fn normalize_codes<I, S>(codes: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut seen = HashSet::new();
    let mut normalized = Vec::new();

    for raw in codes {
        let code = raw.as_ref().trim().to_lowercase();
        if code.is_empty() || !seen.insert(code.clone()) {
            continue;
        }
        normalized.push(code);
    }

    normalized
}

pub async fn run_batch(
    codes: Vec<String>,
    config: DownloaderConfig,
    progress: Option<ProgressCallback>,
) -> Result<BatchReport> {
    let config = config.normalized();
    let codes = normalize_codes(codes);
    if codes.is_empty() {
        bail!("no video codes provided");
    }

    emit(
        &progress,
        ProgressEvent::BatchStarted {
            total: codes.len(),
            video_concurrency: config.video_concurrency.max(1),
            segment_concurrency: config.segment_concurrency.max(1),
        },
    );

    for code in &codes {
        emit(&progress, ProgressEvent::VideoQueued { code: code.clone() });
    }

    let client = build_http_client(&config)?;
    let key_cache = Arc::new(KeyCache::default());
    let shared_config = Arc::new(config.clone());
    let mut report = BatchReport::default();

    let mut jobs = futures::stream::iter(codes.into_iter().map(|code| {
        let client = client.clone();
        let config = shared_config.clone();
        let key_cache = key_cache.clone();
        let progress = progress.clone();

        async move {
            let result =
                process_video(code.clone(), client, config, key_cache, progress, None).await;
            (code, result)
        }
    }))
    .buffer_unordered(config.video_concurrency.max(1));

    while let Some((code, result)) = jobs.next().await {
        match result {
            Ok(output_path) => report.successes.push(DownloadSuccess { code, output_path }),
            Err(error) => {
                let message = format!("{error:#}");
                emit(
                    &progress,
                    ProgressEvent::VideoFailed {
                        code: code.clone(),
                        error: message.clone(),
                    },
                );
                report.failures.push(DownloadFailure {
                    code,
                    error: message,
                });
            }
        }
    }

    emit(
        &progress,
        ProgressEvent::BatchFinished {
            succeeded: report.successes.len(),
            failed: report.failures.len(),
        },
    );

    Ok(report)
}

pub async fn run_video(
    code: String,
    config: DownloaderConfig,
    progress: Option<ProgressCallback>,
    cancel: Option<CancelFlag>,
) -> Result<PathBuf> {
    let config = config.normalized();
    let code = normalize_codes([code])
        .into_iter()
        .next()
        .context("no video code provided")?;

    let client = build_http_client(&config)?;
    let key_cache = Arc::new(KeyCache::default());
    process_video(code, client, Arc::new(config), key_cache, progress, cancel).await
}

fn build_http_client(config: &DownloaderConfig) -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(config.timeout_seconds.max(1)))
        .default_headers(default_request_headers())
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36",
        )
        .build()
        .context("failed to create HTTP client")
}

fn default_request_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(REFERER, HeaderValue::from_static("https://jable.tv/"));
    headers.insert(ORIGIN, HeaderValue::from_static("https://jable.tv"));
    headers
}

fn emit(progress: &Option<ProgressCallback>, event: ProgressEvent) {
    if let Some(progress) = progress {
        progress(event);
    }
}

fn emit_stage(
    progress: &Option<ProgressCallback>,
    code: &str,
    stage: VideoStage,
    detail: impl Into<String>,
) {
    emit(
        progress,
        ProgressEvent::VideoStage {
            code: code.to_owned(),
            stage,
            detail: detail.into(),
        },
    );
}

fn cancel_requested(cancel: Option<&CancelFlag>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

fn ensure_not_canceled(cancel: Option<&CancelFlag>) -> Result<()> {
    if cancel_requested(cancel) {
        bail!(USER_CANCELED_MESSAGE);
    }
    Ok(())
}

async fn process_video(
    code: String,
    client: Client,
    config: Arc<DownloaderConfig>,
    key_cache: Arc<KeyCache>,
    progress: Option<ProgressCallback>,
    cancel: Option<CancelFlag>,
) -> Result<PathBuf> {
    let output_dir = config.output_root.join(&code);
    let segment_dir = output_dir.join("segments");

    ensure_not_canceled(cancel.as_ref())?;

    ensure_not_canceled(cancel.as_ref())?;
    emit_stage(
        &progress,
        &code,
        VideoStage::FetchingPage,
        "Loading video page",
    );
    let page_url = build_page_url(&config.page_url_template, &code)?;
    let html = get_text_with_retry(&client, page_url.clone(), config.request_retries)
        .await
        .with_context(|| format!("[{code}] failed to fetch page"))?;
    let video_title = extract_video_title(&html, &code);
    let output_stem = sanitize_output_stem(&video_title, &code);
    let merged_ts = output_dir.join(format!("raw_{output_stem}.ts"));
    let output_mp4 = output_dir.join(format!("{output_stem}.mp4"));

    emit(
        &progress,
        ProgressEvent::VideoMetadata {
            code: code.clone(),
            title: video_title,
        },
    );

    if file_exists(&output_mp4).await && !config.overwrite {
        emit_stage(
            &progress,
            &code,
            VideoStage::Skipped,
            "Output file already exists",
        );
        emit(
            &progress,
            ProgressEvent::VideoFinished {
                code,
                output: output_mp4.clone(),
            },
        );
        return Ok(output_mp4);
    }

    fs::create_dir_all(&segment_dir)
        .await
        .with_context(|| format!("[{code}] failed to create output directory"))?;

    ensure_not_canceled(cancel.as_ref())?;
    emit_stage(
        &progress,
        &code,
        VideoStage::ResolvingPlaylist,
        "Extracting media playlist",
    );
    let playlist_url = extract_m3u8_url(&page_url, &html)
        .with_context(|| format!("[{code}] no m3u8 playlist found"))?;
    let playlist = load_media_playlist(&client, &playlist_url, config.request_retries)
        .await
        .with_context(|| format!("[{code}] failed to resolve media playlist"))?;

    ensure_not_canceled(cancel.as_ref())?;
    if playlist.segments.is_empty() {
        bail!("[{code}] playlist contains no downloadable segments");
    }

    emit_stage(
        &progress,
        &code,
        VideoStage::DownloadingSegments,
        format!("Downloading {} segments", playlist.segments.len()),
    );
    let segment_paths = download_segments(
        &code,
        &client,
        &playlist,
        &segment_dir,
        config.segment_concurrency.max(1),
        config.request_retries.max(1),
        key_cache,
        progress.clone(),
        cancel.clone(),
    )
    .await?;

    ensure_not_canceled(cancel.as_ref())?;
    emit_stage(
        &progress,
        &code,
        VideoStage::MergingSegments,
        "Merging transport stream",
    );
    merge_segments(&segment_paths, &merged_ts, cancel.clone())
        .await
        .with_context(|| format!("[{code}] failed to merge segments"))?;

    ensure_not_canceled(cancel.as_ref())?;
    emit_stage(
        &progress,
        &code,
        VideoStage::ProcessingMedia,
        "Running ffmpeg",
    );
    run_ffmpeg(&config, &merged_ts, &output_mp4, cancel.clone())
        .await
        .with_context(|| format!("[{code}] ffmpeg failed"))?;

    if !config.keep_intermediate {
        cleanup_intermediate(&segment_paths, &merged_ts, &segment_dir).await;
    }

    emit_stage(&progress, &code, VideoStage::Finished, "Completed");
    emit(
        &progress,
        ProgressEvent::VideoFinished {
            code,
            output: output_mp4.clone(),
        },
    );

    Ok(output_mp4)
}

fn build_page_url(template: &str, code: &str) -> Result<Url> {
    let url = template.replace("{code}", code);
    Url::parse(&url).with_context(|| format!("invalid page URL: {url}"))
}

fn extract_video_title(html: &str, code: &str) -> String {
    for key in ["og:title", "twitter:title"] {
        if let Some(title) = extract_meta_content(html, key) {
            return normalize_video_title(&title, code);
        }
    }

    if let Ok(title_regex) = Regex::new(r"(?is)<title>\s*(?P<title>.*?)\s*</title>") {
        if let Some(captures) = title_regex.captures(html) {
            if let Some(title) = captures.name("title") {
                return normalize_video_title(title.as_str(), code);
            }
        }
    }

    code.to_uppercase()
}

fn extract_meta_content(html: &str, key: &str) -> Option<String> {
    let escaped = regex::escape(key);
    let patterns = [
        format!(
            r#"(?is)<meta[^>]+(?:property|name)\s*=\s*["']{escaped}["'][^>]+content\s*=\s*["'](?P<title>.*?)["']"#
        ),
        format!(
            r#"(?is)<meta[^>]+content\s*=\s*["'](?P<title>.*?)["'][^>]+(?:property|name)\s*=\s*["']{escaped}["']"#
        ),
    ];

    for pattern in patterns {
        if let Ok(regex) = Regex::new(&pattern) {
            if let Some(captures) = regex.captures(html) {
                if let Some(title) = captures.name("title") {
                    return Some(title.as_str().to_owned());
                }
            }
        }
    }

    None
}

fn normalize_video_title(raw: &str, code: &str) -> String {
    let mut title = decode_html_entities(raw);
    for marker in [" - Jable.TV", " | Jable.TV", " - Jable", " | Jable"] {
        if let Some((prefix, _)) = title.split_once(marker) {
            title = prefix.to_owned();
        }
    }

    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.trim().is_empty() {
        code.to_uppercase()
    } else {
        title.trim().to_owned()
    }
}

fn decode_html_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn sanitize_output_stem(title: &str, code: &str) -> String {
    let mut sanitized = title
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            _ if ch.is_control() => ' ',
            _ => ch,
        })
        .collect::<String>();

    sanitized = sanitized.split_whitespace().collect::<Vec<_>>().join(" ");
    sanitized = sanitized
        .trim_matches(|ch: char| ch == ' ' || ch == '.')
        .to_owned();

    if sanitized.is_empty() {
        code.to_uppercase()
    } else {
        sanitized.chars().take(160).collect()
    }
}

fn extract_m3u8_url(base_url: &Url, html: &str) -> Result<Url> {
    let normalized = html.replace("\\/", "/");
    let regex =
        Regex::new(r#"(?P<url>(?:https?://|/|\.{1,2}/)?[^"'<>\s]+\.m3u8(?:\?[^"'<>\s]*)?)"#)
            .context("failed to build m3u8 regex")?;

    for captures in regex.captures_iter(&normalized) {
        let candidate = captures.name("url").map(|m| m.as_str()).unwrap_or_default();
        if candidate.is_empty() {
            continue;
        }

        if let Ok(url) = Url::parse(candidate) {
            return Ok(url);
        }

        if let Ok(url) = base_url.join(candidate) {
            return Ok(url);
        }
    }

    Err(anyhow!("no playable m3u8 URL found"))
}

async fn load_media_playlist(
    client: &Client,
    initial_url: &Url,
    retries: usize,
) -> Result<MediaPlaylist> {
    let mut current = initial_url.clone();

    loop {
        let body = get_text_with_retry(client, current.clone(), retries)
            .await
            .with_context(|| format!("failed to fetch playlist: {current}"))?;

        if let Some(next_variant) = select_variant_playlist(&current, &body)? {
            current = next_variant;
            continue;
        }

        return parse_media_playlist(&current, &body);
    }
}

fn select_variant_playlist(base_url: &Url, body: &str) -> Result<Option<Url>> {
    let mut variants = Vec::new();
    let mut lines = body.lines().map(str::trim);

    while let Some(line) = lines.next() {
        if !line.starts_with("#EXT-X-STREAM-INF:") {
            continue;
        }

        let attributes = parse_attribute_list(line.trim_start_matches("#EXT-X-STREAM-INF:"));
        let bandwidth = attributes
            .get("BANDWIDTH")
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);

        let mut next_uri = None;
        for candidate in lines.by_ref() {
            if candidate.is_empty() || candidate.starts_with('#') {
                continue;
            }
            next_uri = Some(candidate.to_owned());
            break;
        }

        if let Some(uri) = next_uri {
            let url = base_url
                .join(&uri)
                .with_context(|| format!("invalid variant playlist URL: {uri}"))?;
            variants.push((bandwidth, url));
        }
    }

    Ok(variants
        .into_iter()
        .max_by_key(|(bandwidth, _)| *bandwidth)
        .map(|(_, url)| url))
}

fn parse_media_playlist(base_url: &Url, body: &str) -> Result<MediaPlaylist> {
    if !body.contains("#EXTM3U") {
        bail!("invalid m3u8 document");
    }

    let mut media_sequence = 0_u64;
    let mut current_sequence = 0_u64;
    let mut current_key = None;
    let mut segments = Vec::new();

    for line in body.lines().map(str::trim) {
        if line.is_empty() {
            continue;
        }

        if let Some(value) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            media_sequence = value
                .parse::<u64>()
                .with_context(|| format!("invalid MEDIA-SEQUENCE: {value}"))?;
            current_sequence = media_sequence;
            continue;
        }

        if let Some(attrs) = line.strip_prefix("#EXT-X-KEY:") {
            current_key = parse_encryption_key(base_url, attrs)?;
            continue;
        }

        if line.starts_with('#') {
            continue;
        }

        let url = base_url
            .join(line)
            .with_context(|| format!("invalid segment URL: {line}"))?;
        segments.push(SegmentSpec {
            index: segments.len(),
            sequence_number: current_sequence,
            url,
            encryption: current_key.clone(),
        });
        current_sequence += 1;
    }

    if segments.is_empty() && media_sequence > 0 {
        bail!("playlist contains no segments");
    }

    Ok(MediaPlaylist { segments })
}

fn parse_encryption_key(base_url: &Url, attrs: &str) -> Result<Option<Encryption>> {
    let attrs = parse_attribute_list(attrs);
    let method = attrs
        .get("METHOD")
        .map(String::as_str)
        .unwrap_or("NONE")
        .to_uppercase();

    if method == "NONE" {
        return Ok(None);
    }

    if method != "AES-128" {
        bail!("unsupported encryption method: {method}");
    }

    let uri = attrs
        .get("URI")
        .context("AES-128 playlist key is missing URI")?;
    let key_url = base_url
        .join(uri)
        .with_context(|| format!("invalid key URL: {uri}"))?;
    let iv = attrs.get("IV").map(|value| parse_iv(value)).transpose()?;

    Ok(Some(Encryption { key_url, iv }))
}

fn parse_attribute_list(input: &str) -> HashMap<String, String> {
    let mut result = HashMap::new();
    let mut current = String::new();
    let mut in_quotes = false;

    for ch in input.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                current.push(ch);
            }
            ',' if !in_quotes => {
                insert_attribute(&mut result, &current);
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    insert_attribute(&mut result, &current);
    result
}

fn insert_attribute(map: &mut HashMap<String, String>, fragment: &str) {
    if let Some((key, value)) = fragment.split_once('=') {
        map.insert(
            key.trim().to_uppercase(),
            value.trim().trim_matches('"').to_owned(),
        );
    }
}

fn parse_iv(value: &str) -> Result<[u8; 16]> {
    let hex = value
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    if hex.len() > 32 {
        bail!("IV is longer than 16 bytes: {value}");
    }

    let padded = format!("{hex:0>32}");
    let mut iv = [0_u8; 16];
    for index in 0..16 {
        let offset = index * 2;
        iv[index] = u8::from_str_radix(&padded[offset..offset + 2], 16)
            .with_context(|| format!("invalid IV hex value: {value}"))?;
    }

    Ok(iv)
}

async fn download_segments(
    code: &str,
    client: &Client,
    playlist: &MediaPlaylist,
    segment_dir: &Path,
    concurrency: usize,
    retries: usize,
    key_cache: Arc<KeyCache>,
    progress: Option<ProgressCallback>,
    cancel: Option<CancelFlag>,
) -> Result<Vec<PathBuf>> {
    let total = playlist.segments.len();
    let mut paths = vec![PathBuf::new(); total];
    let mut completed = 0_usize;
    let code_owned = code.to_owned();

    let mut tasks = futures::stream::iter(playlist.segments.clone().into_iter().map(|segment| {
        let client = client.clone();
        let segment_dir = segment_dir.to_path_buf();
        let key_cache = key_cache.clone();
        let cancel = cancel.clone();

        async move {
            ensure_not_canceled(cancel.as_ref())?;
            let path =
                download_segment(&client, &segment, &segment_dir, retries, key_cache, cancel)
                    .await?;
            Ok::<(usize, PathBuf), anyhow::Error>((segment.index, path))
        }
    }))
    .buffer_unordered(concurrency.max(1));

    while let Some(item) = tasks.next().await {
        ensure_not_canceled(cancel.as_ref())?;
        let (index, path) = item?;
        paths[index] = path;
        completed += 1;

        emit(
            &progress,
            ProgressEvent::SegmentProgress {
                code: code_owned.clone(),
                completed,
                total,
            },
        );
    }

    ensure_not_canceled(cancel.as_ref())?;
    Ok(paths)
}

async fn download_segment(
    client: &Client,
    segment: &SegmentSpec,
    segment_dir: &Path,
    retries: usize,
    key_cache: Arc<KeyCache>,
    cancel: Option<CancelFlag>,
) -> Result<PathBuf> {
    let filename = format!("{:05}.ts", segment.index + 1);
    let path = segment_dir.join(filename);

    ensure_not_canceled(cancel.as_ref())?;
    if let Ok(metadata) = fs::metadata(&path).await {
        if metadata.len() > 0 {
            return Ok(path);
        }
    }

    let mut bytes = get_bytes_with_retry(client, segment.url.clone(), retries)
        .await
        .with_context(|| format!("failed to download segment: {}", segment.url))?;

    if let Some(encryption) = &segment.encryption {
        ensure_not_canceled(cancel.as_ref())?;
        let key = key_cache
            .get_or_fetch(client, &encryption.key_url, retries)
            .await
            .with_context(|| format!("failed to fetch playlist key: {}", encryption.key_url))?;
        let iv = encryption
            .iv
            .unwrap_or_else(|| iv_from_sequence(segment.sequence_number));
        bytes = decrypt_segment(bytes, key.as_slice(), iv)
            .with_context(|| format!("failed to decrypt segment: {}", segment.url))?;
    }

    ensure_not_canceled(cancel.as_ref())?;
    fs::write(&path, &bytes)
        .await
        .with_context(|| format!("failed to write segment: {}", path.display()))?;
    Ok(path)
}

fn iv_from_sequence(sequence: u64) -> [u8; 16] {
    let mut iv = [0_u8; 16];
    iv[8..].copy_from_slice(&sequence.to_be_bytes());
    iv
}

fn decrypt_segment(bytes: Vec<u8>, key: &[u8], iv: [u8; 16]) -> Result<Vec<u8>> {
    if key.len() != 16 {
        bail!("AES-128 key length is not 16 bytes");
    }

    let decryptor = Aes128CbcDec::new_from_slices(key, &iv)
        .map_err(|_| anyhow!("failed to initialize AES-128 CBC decryptor"))?;

    let mut padded = bytes.clone();
    if let Ok(data) = decryptor.decrypt_padded_mut::<Pkcs7>(&mut padded) {
        return Ok(<[u8]>::to_vec(data));
    }

    let mut raw = bytes;
    let decryptor = Aes128CbcDec::new_from_slices(key, &iv)
        .map_err(|_| anyhow!("failed to initialize AES-128 CBC decryptor"))?;
    let data = decryptor
        .decrypt_padded_mut::<NoPadding>(&mut raw)
        .map_err(|_| anyhow!("failed to decrypt segment without padding"))?;
    Ok(<[u8]>::to_vec(data))
}

async fn merge_segments(
    segment_paths: &[PathBuf],
    output: &Path,
    cancel: Option<CancelFlag>,
) -> Result<()> {
    let file = fs::File::create(output)
        .await
        .with_context(|| format!("failed to create output file: {}", output.display()))?;
    let mut writer = BufWriter::new(file);

    for segment in segment_paths {
        ensure_not_canceled(cancel.as_ref())?;
        let mut input = fs::File::open(segment)
            .await
            .with_context(|| format!("failed to open segment: {}", segment.display()))?;
        tokio::io::copy(&mut input, &mut writer)
            .await
            .with_context(|| format!("failed to merge segment: {}", segment.display()))?;
    }

    writer
        .flush()
        .await
        .context("failed to flush output file")?;
    Ok(())
}

async fn run_ffmpeg(
    config: &DownloaderConfig,
    input: &Path,
    output: &Path,
    cancel: Option<CancelFlag>,
) -> Result<()> {
    let ffmpeg_bin = resolve_ffmpeg_binary(
        &config.ffmpeg_bin,
        std::env::current_exe().ok().as_deref(),
    );
    let mut command = Command::new(&ffmpeg_bin);
    command.arg(if config.overwrite { "-y" } else { "-n" });
    command.arg("-i").arg(input);
    command.arg("-c:v").arg(&config.video_codec);
    command.arg("-c:a").arg(&config.audio_codec);

    if let Some(threads) = config.ffmpeg_threads {
        command.arg("-threads").arg(threads.to_string());
    }

    if let Some(bitrate) = &config.video_bitrate {
        command.arg("-b:v").arg(bitrate);
    }

    command.arg(output);

    let mut child = command.spawn().context("failed to launch ffmpeg")?;

    loop {
        if cancel_requested(cancel.as_ref()) {
            let _ = child.kill().await;
            bail!(USER_CANCELED_MESSAGE);
        }

        if let Some(status) = child.try_wait().context("failed to wait for ffmpeg")? {
            if !status.success() {
                bail!("ffmpeg exited unsuccessfully: {status}");
            }
            return Ok(());
        }

        sleep(Duration::from_millis(200)).await;
    }
}

fn resolve_ffmpeg_binary(configured: &str, current_exe: Option<&Path>) -> PathBuf {
    let configured_path = PathBuf::from(configured);
    if configured_path.is_absolute() || configured.contains('/') || configured.contains('\\') {
        return configured_path;
    }

    if let Some(current_exe) = current_exe {
        if let Some(exe_dir) = current_exe.parent() {
            let mut candidates = vec![exe_dir.join(configured)];
            #[cfg(windows)]
            if configured_path.extension().is_none() {
                candidates.push(exe_dir.join(format!("{configured}.exe")));
            }

            for candidate in candidates {
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
    }

    configured_path
}

async fn cleanup_intermediate(segment_paths: &[PathBuf], merged_ts: &Path, segment_dir: &Path) {
    for path in segment_paths {
        let _ = fs::remove_file(path).await;
    }
    let _ = fs::remove_file(merged_ts).await;
    let _ = fs::remove_dir(segment_dir).await;
}

async fn file_exists(path: &Path) -> bool {
    fs::metadata(path).await.is_ok()
}

async fn get_text_with_retry(client: &Client, url: Url, retries: usize) -> Result<String> {
    let fallback_url = url.clone();
    match get_bytes_with_retry(client, url, retries).await {
        Ok(bytes) => String::from_utf8(bytes).context("response body is not valid UTF-8"),
        Err(error) => {
            #[cfg(windows)]
            {
                if should_use_powershell_fallback(&fallback_url) {
                    return fetch_text_via_powershell(&fallback_url)
                        .await
                        .with_context(|| {
                            format!(
                                "request failed first, then PowerShell fallback failed: {error:#}"
                            )
                        });
                }
            }

            Err(error)
        }
    }
}

async fn get_bytes_with_retry(client: &Client, url: Url, retries: usize) -> Result<Vec<u8>> {
    let mut attempt = 0_usize;
    let retry_count = retries.max(1);
    let mut last_error = None;

    while attempt < retry_count {
        attempt += 1;
        match client.get(url.clone()).send().await {
            Ok(response) => match response.error_for_status() {
                Ok(response) => match response.bytes().await {
                    Ok(bytes) => return Ok(bytes.to_vec()),
                    Err(error) => {
                        last_error = Some(
                            anyhow!(error).context(format!("failed to read response body: {url}")),
                        )
                    }
                },
                Err(error) => last_error = Some(error.into()),
            },
            Err(error) => last_error = Some(error.into()),
        }

        if attempt < retry_count {
            sleep(Duration::from_millis(250 * attempt as u64)).await;
        }
    }

    let error = last_error.unwrap_or_else(|| anyhow!("request failed: {url}"));

    #[cfg(windows)]
    {
        if should_use_curl_fallback(&url) {
            return fetch_bytes_via_curl(&url).await.with_context(|| {
                format!("request failed first, then curl fallback failed: {error:#}")
            });
        }
    }

    Err(error)
}

#[cfg(windows)]
fn should_use_powershell_fallback(url: &Url) -> bool {
    matches!(url.host_str(), Some(host) if host.eq_ignore_ascii_case("jable.tv") || host.ends_with(".jable.tv"))
}

#[cfg(windows)]
fn should_use_curl_fallback(url: &Url) -> bool {
    !should_use_powershell_fallback(url)
}

#[cfg(windows)]
async fn fetch_text_via_powershell(url: &Url) -> Result<String> {
    let escaped_url = url.as_str().replace('\'', "''");
    let script = format!(
        r#"
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$headers = @{{
  'User-Agent' = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36'
  'Referer' = 'https://jable.tv/'
  'Origin' = 'https://jable.tv'
}}
(Invoke-WebRequest -Uri '{escaped_url}' -UseBasicParsing -Headers $headers).Content
"#
    );

    let output = Command::new("powershell")
        .arg("-NoProfile")
        .arg("-Command")
        .arg(script)
        .output()
        .await
        .context("failed to launch PowerShell fallback")?;

    if !output.status.success() {
        bail!(
            "PowerShell fallback exited unsuccessfully: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    String::from_utf8(output.stdout).context("PowerShell fallback returned non-UTF8 text")
}

#[cfg(windows)]
async fn fetch_bytes_via_curl(url: &Url) -> Result<Vec<u8>> {
    let output = Command::new("curl.exe")
        .arg("--location")
        .arg("--silent")
        .arg("--show-error")
        .arg("--fail")
        .arg("--connect-timeout")
        .arg("20")
        .arg("--retry")
        .arg("2")
        .arg("--retry-all-errors")
        .arg("--user-agent")
        .arg("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
        .arg("--referer")
        .arg("https://jable.tv/")
        .arg("--header")
        .arg("Origin: https://jable.tv")
        .arg(url.as_str())
        .output()
        .await
        .context("failed to launch curl fallback")?;

    if !output.status.success() {
        bail!(
            "curl fallback exited unsuccessfully: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    Ok(output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_codes_deduplicates_and_cleans() {
        let codes = normalize_codes([" ABP-123 ", "abp-123", "", "IPX-001"]);
        assert_eq!(codes, vec!["abp-123", "ipx-001"]);
    }

    #[test]
    fn parse_attrs_keeps_quoted_values() {
        let attrs = parse_attribute_list(r#"METHOD=AES-128,URI="key.key",IV=0x000F"#);
        assert_eq!(attrs.get("METHOD").map(String::as_str), Some("AES-128"));
        assert_eq!(attrs.get("URI").map(String::as_str), Some("key.key"));
        assert_eq!(attrs.get("IV").map(String::as_str), Some("0x000F"));
    }

    #[test]
    fn parse_variant_playlist_picks_highest_bandwidth() {
        let base = Url::parse("https://example.com/master.m3u8").unwrap();
        let body = "#EXTM3U\n\
                    #EXT-X-STREAM-INF:BANDWIDTH=1000\n\
                    low.m3u8\n\
                    #EXT-X-STREAM-INF:BANDWIDTH=8000\n\
                    high.m3u8\n";

        let selected = select_variant_playlist(&base, body).unwrap().unwrap();
        assert_eq!(selected.as_str(), "https://example.com/high.m3u8");
    }

    #[test]
    fn parse_media_playlist_carries_key_and_sequence() {
        let base = Url::parse("https://example.com/path/index.m3u8").unwrap();
        let body = "#EXTM3U\n\
                    #EXT-X-MEDIA-SEQUENCE:42\n\
                    #EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n\
                    #EXTINF:4,\n\
                    seg-1.ts\n\
                    #EXTINF:4,\n\
                    seg-2.ts\n";

        let playlist = parse_media_playlist(&base, body).unwrap();
        assert_eq!(playlist.segments.len(), 2);
        assert_eq!(playlist.segments[0].sequence_number, 42);
        assert_eq!(playlist.segments[1].sequence_number, 43);
        assert_eq!(
            playlist.segments[0]
                .encryption
                .as_ref()
                .unwrap()
                .key_url
                .as_str(),
            "https://example.com/path/key.bin"
        );
    }

    #[test]
    fn parse_iv_left_pads_short_values() {
        let iv = parse_iv("0x1A").unwrap();
        assert_eq!(iv[15], 0x1A);
        assert!(iv[..15].iter().all(|b| *b == 0));
    }

    #[test]
    fn http_client_includes_jable_origin_headers() {
        let headers = default_request_headers();
        assert_eq!(headers.get(REFERER).unwrap(), "https://jable.tv/");
        assert_eq!(headers.get(ORIGIN).unwrap(), "https://jable.tv");
    }

    #[test]
    fn extract_video_title_prefers_og_title() {
        let html = r#"
            <html>
              <head>
                <meta property="og:title" content="ABP-123 Sample &amp; Title"/>
                <title>Fallback - Jable.TV</title>
              </head>
            </html>
        "#;

        assert_eq!(
            extract_video_title(html, "abp-123"),
            "ABP-123 Sample & Title"
        );
    }

    #[test]
    fn sanitize_output_stem_removes_windows_invalid_characters() {
        let title = r#"ABP-123 A/B:C*D?"Quoted"|Name"#;
        assert_eq!(
            sanitize_output_stem(title, "abp-123"),
            "ABP-123 A B C D Quoted Name"
        );
    }

    #[test]
    fn resolve_ffmpeg_binary_preserves_custom_relative_path() {
        assert_eq!(
            resolve_ffmpeg_binary(r".\tools\ffmpeg.exe", None),
            PathBuf::from(r".\tools\ffmpeg.exe")
        );
    }

    #[cfg(windows)]
    #[test]
    fn resolve_ffmpeg_binary_prefers_bundled_copy_next_to_exe() {
        let unique = format!(
            "jabeltv-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let root = std::env::temp_dir().join(unique);
        let package_dir = root.join("package");
        std::fs::create_dir_all(&package_dir).unwrap();

        let current_exe = package_dir.join("jabeltv-gui.exe");
        let bundled_ffmpeg = package_dir.join("ffmpeg.exe");
        std::fs::write(&current_exe, []).unwrap();
        std::fs::write(&bundled_ffmpeg, []).unwrap();

        assert_eq!(
            resolve_ffmpeg_binary("ffmpeg", Some(current_exe.as_path())),
            bundled_ffmpeg
        );

        let _ = std::fs::remove_dir_all(root);
    }
}

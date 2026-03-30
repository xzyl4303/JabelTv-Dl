use std::io::{self, Write};
use std::sync::Arc;

use anyhow::{Result, bail};
use clap::Parser;
use jabeltv::{DownloaderConfig, ProgressCallback, ProgressEvent, run_batch};

#[derive(Debug, Clone, Parser)]
#[command(
    name = "jabeltv",
    version,
    about = "Rust CLI for downloading Jable videos"
)]
struct Args {
    #[arg(value_name = "CODE")]
    codes: Vec<String>,

    #[arg(long, default_value = ".")]
    output_root: std::path::PathBuf,

    #[arg(long, default_value_t = jabeltv::default_video_concurrency())]
    video_concurrency: usize,

    #[arg(long, default_value_t = jabeltv::default_segment_concurrency())]
    segment_concurrency: usize,

    #[arg(long, default_value_t = 3)]
    request_retries: usize,

    #[arg(long, default_value_t = 20)]
    timeout_seconds: u64,

    #[arg(long, default_value = "https://jable.tv/videos/{code}/")]
    page_url_template: String,

    #[arg(long, default_value = "ffmpeg")]
    ffmpeg_bin: String,

    #[arg(long, default_value = "copy")]
    video_codec: String,

    #[arg(long, default_value = "copy")]
    audio_codec: String,

    #[arg(long)]
    video_bitrate: Option<String>,

    #[arg(long)]
    ffmpeg_threads: Option<usize>,

    #[arg(long)]
    overwrite: bool,

    #[arg(long)]
    keep_intermediate: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let codes = collect_codes(args.codes)?;
    if codes.is_empty() {
        bail!("no video codes provided");
    }

    let config = DownloaderConfig {
        output_root: args.output_root,
        video_concurrency: args.video_concurrency.max(1),
        segment_concurrency: args.segment_concurrency.max(1),
        request_retries: args.request_retries.max(1),
        timeout_seconds: args.timeout_seconds.max(1),
        page_url_template: args.page_url_template,
        ffmpeg_bin: args.ffmpeg_bin,
        video_codec: args.video_codec,
        audio_codec: args.audio_codec,
        video_bitrate: args.video_bitrate,
        ffmpeg_threads: args.ffmpeg_threads,
        overwrite: args.overwrite,
        keep_intermediate: args.keep_intermediate,
    };

    let progress: ProgressCallback = Arc::new(|event| match event {
        ProgressEvent::BatchStarted {
            total,
            video_concurrency,
            segment_concurrency,
        } => {
            println!(
                "Starting {total} job(s) with video concurrency {video_concurrency} and segment concurrency {segment_concurrency}"
            );
        }
        ProgressEvent::VideoQueued { code } => {
            println!("[{code}] queued");
        }
        ProgressEvent::VideoMetadata { code, title } => {
            println!("[{code}] title -> {title}");
        }
        ProgressEvent::VideoStage {
            code,
            stage,
            detail,
        } => {
            println!("[{code}] {} - {detail}", stage.label());
        }
        ProgressEvent::SegmentProgress {
            code,
            completed,
            total,
        } => {
            if completed == total || completed % 25 == 0 {
                println!("[{code}] segments {completed}/{total}");
            }
        }
        ProgressEvent::VideoFinished { code, output } => {
            println!("[{code}] finished -> {}", output.display());
        }
        ProgressEvent::VideoFailed { code, error } => {
            eprintln!("[{code}] failed: {error}");
        }
        ProgressEvent::BatchFinished { succeeded, failed } => {
            println!("Completed batch: {succeeded} succeeded, {failed} failed");
        }
    });

    let report = run_batch(codes, config, Some(progress)).await?;
    if report.has_failures() {
        bail!("one or more jobs failed");
    }

    Ok(())
}

fn collect_codes(initial_codes: Vec<String>) -> Result<Vec<String>> {
    if !initial_codes.is_empty() {
        return Ok(jabeltv::normalize_codes(initial_codes));
    }

    println!("Enter video codes, one per line. Submit an empty line to start:");
    let mut codes = Vec::new();

    loop {
        print!("> ");
        io::stdout().flush()?;

        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        let code = line.trim();
        if code.is_empty() {
            break;
        }

        codes.push(code.to_owned());
    }

    Ok(jabeltv::normalize_codes(codes))
}

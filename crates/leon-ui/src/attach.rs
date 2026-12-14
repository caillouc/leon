//! What the user puts in a message besides typing it: long pastes folded
//! into boxes (CONV-12) and images, pasted or dropped on the message box
//! (CONV-18). Each stands in the text as a token, "[Image #1]" for an
//! image; removing the token removes what it stands for. Any other file
//! pasted or dropped goes in as its path (CONV-24).

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{ClipboardEntry, Context, Entity, ExternalPaths, Focusable, ImageFormat, Window};
use gpui_component::input::{InlineToken, InputContent, TextareaState};
use leon_core::ports::{Image, image_mime};

use crate::workspace::Workspace;

/// A message's long pastes and images, by the index in their token's id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Put {
    pub pasted: Vec<String>,
    pub images: Vec<Image>,
}

impl Put {
    pub(crate) fn is_empty(&self) -> bool {
        self.pasted.is_empty() && self.images.is_empty()
    }
}

/// Ids of images' tokens: this, then the image's index.
const IMAGE_ID: &str = "image-";

/// The token an image stands as, where it was put: "[Image #1]", as the
/// Claude CLI writes it.
fn image_token(ix: usize) -> InlineToken {
    let name = format!("[Image #{}]", ix + 1);
    InlineToken::new(format!("{IMAGE_ID}{ix}"), name.clone()).with_label(name)
}

/// The images whose token is still in the text, in its order.
pub(crate) fn images_in(content: &InputContent, images: &[Image]) -> Vec<Image> {
    content
        .tokens()
        .iter()
        .filter_map(|span| {
            span.token()
                .id()
                .strip_prefix(IMAGE_ID)?
                .parse::<usize>()
                .ok()
        })
        .filter_map(|ix| images.get(ix).cloned())
        .collect()
}

/// A queued message back in the message box, to change it (CONV-19): its
/// "[Image #N]" marks tokens again, for `images` in order. Returns the
/// box's content and the images it holds a token for.
pub(crate) fn restore(text: &str, images: &[Image]) -> (InputContent, Vec<Image>) {
    let mut out = String::new();
    let mut spans = Vec::new();
    let mut put = Vec::new();
    let mut rest = text;
    while let (Some(start), Some(image)) = (rest.find("[Image #"), images.get(put.len())) {
        let Some(len) = rest[start..].find(']').map(|end| end + 1) else {
            break;
        };
        out.push_str(&rest[..start]);
        let token = image_token(put.len());
        let at = out.len();
        out.push_str(token.text());
        spans.push((at..out.len(), token));
        put.push(image.clone());
        rest = &rest[start + len..];
    }
    out.push_str(rest);
    let content = spans
        .into_iter()
        .fold(InputContent::new(out), |content, (range, token)| {
            content.clone().with_token(range, token).unwrap_or(content)
        });
    (content, put)
}

/// A pasted image's file extension: the formats the CLIs take.
fn pasted_ext(format: ImageFormat) -> Option<&'static str> {
    match format {
        ImageFormat::Png => Some("png"),
        ImageFormat::Jpeg => Some("jpg"),
        ImageFormat::Gif => Some("gif"),
        ImageFormat::Webp => Some("webp"),
        _ => None,
    }
}

/// What files give a message: the images the CLIs take, and the paths of
/// the other files, for the agent to open (CONV-24).
type Files = (Vec<Image>, Vec<PathBuf>);

/// `paths` split into images and other files.
fn files(paths: &[PathBuf]) -> Files {
    let (images, others): (Vec<&PathBuf>, Vec<&PathBuf>) =
        paths.iter().partition(|p| image_mime(p).is_some());
    (
        images.into_iter().map(|p| Image::File(p.clone())).collect(),
        others.into_iter().cloned().collect(),
    )
}

/// What a clipboard's content gives: an image, or files copied.
pub(crate) fn clipboard_files(entries: &[ClipboardEntry]) -> Files {
    let (mut images, mut others) = (Vec::new(), Vec::new());
    for entry in entries {
        match entry {
            ClipboardEntry::Image(image) => {
                images.extend(pasted_ext(image.format).map(|ext| Image::Pasted {
                    bytes: Arc::from(image.bytes.as_slice()),
                    ext,
                }));
            }
            ClipboardEntry::ExternalPaths(paths) => {
                let (more, rest) = files(paths.paths());
                images.extend(more);
                others.extend(rest);
            }
            ClipboardEntry::String(_) => {}
        }
    }
    (images, others)
}

/// The text `paths` go in as: each full path, quoted when it holds a
/// space, then a space to go on typing.
fn paths_text(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| {
            let path = p.display().to_string();
            if path.contains(char::is_whitespace) {
                format!("\"{path}\" ")
            } else {
                format!("{path} ")
            }
        })
        .collect()
}

impl Workspace {
    /// Puts `files` in `input` where the caret is: each image as its token,
    /// then the other files' paths. Whether there was any.
    pub(crate) fn put_files(
        &mut self,
        input: &Entity<TextareaState>,
        (images, others): Files,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if images.is_empty() && others.is_empty() {
            return false;
        }
        for image in images {
            let token = image_token(self.put.images.len());
            match input.update(cx, |state, cx| state.replace_with_token(token, window, cx)) {
                Ok(()) => self.put.images.push(image),
                Err(error) => tracing::debug!(?error, "could not put an image in the message"),
            }
        }
        if !others.is_empty() {
            input.update(cx, |state, cx| {
                state.insert(paths_text(&others), window, cx);
            });
        }
        cx.notify();
        true
    }

    /// Files dropped on `input`'s box go in the message.
    pub(crate) fn on_drop(
        &mut self,
        input: &Entity<TextareaState>,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        input.focus_handle(cx).focus(window, cx);
        self.put_files(input, files(paths.paths()), window, cx);
    }
}

/// Whether `path` names an image the CLIs take.
#[cfg(test)]
fn is_image(path: &std::path::Path) -> bool {
    image_mime(path).is_some()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use gpui::{ClipboardEntry, ExternalPaths, Image as GpuiImage, ImageFormat};
    use gpui_component::input::InputContent;
    use leon_core::ports::Image;

    use super::{clipboard_files, files, image_token, images_in, is_image, paths_text, restore};

    #[test]
    fn image_files_go_in_as_images_the_others_as_paths() {
        let dropped = [
            PathBuf::from("/Users/me/shot.png"),
            PathBuf::from("/Users/me/notes.pdf"),
            PathBuf::from("/Users/me/photo.JPEG"),
            PathBuf::from("/Users/me/logo.svg"),
        ];
        assert_eq!(
            files(&dropped),
            (
                vec![
                    Image::File(dropped[0].clone()),
                    Image::File(dropped[2].clone())
                ],
                vec![dropped[1].clone(), dropped[3].clone()]
            )
        );
        assert!(!is_image(Path::new("logo.svg")));
    }

    #[test]
    fn paths_go_in_whole_quoted_when_they_hold_a_space() {
        let cases: [(&[&str], &str); 3] = [
            (&["/a/report.pdf"], "/a/report.pdf "),
            (&["/a/My Docs/b.pdf"], "\"/a/My Docs/b.pdf\" "),
            (&["/a/x.pdf", "/a/dir"], "/a/x.pdf /a/dir "),
        ];
        for (paths, text) in cases {
            let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
            assert_eq!(paths_text(&paths), text, "{paths:?}");
        }
    }

    /// A pasted screenshot is one image; copied files give their images and
    /// the others' paths; a text gives nothing.
    #[test]
    fn a_paste_gives_its_images_and_paths() {
        let screenshot = ClipboardEntry::Image(GpuiImage {
            format: ImageFormat::Png,
            bytes: b"png".to_vec(),
            id: 1,
        });
        let svg = ClipboardEntry::Image(GpuiImage {
            format: ImageFormat::Svg,
            bytes: b"<svg/>".to_vec(),
            id: 2,
        });
        let files = ClipboardEntry::ExternalPaths(ExternalPaths(
            vec![PathBuf::from("/a.gif"), PathBuf::from("/b.md")].into(),
        ));
        assert_eq!(
            clipboard_files(&[screenshot, svg, files]),
            (
                vec![
                    Image::Pasted {
                        bytes: Arc::from(&b"png"[..]),
                        ext: "png"
                    },
                    Image::File(PathBuf::from("/a.gif")),
                ],
                vec![PathBuf::from("/b.md")]
            )
        );
        let text = ClipboardEntry::String(gpui::ClipboardString::new("hi".into()));
        assert_eq!(clipboard_files(&[text]), (vec![], vec![]));
    }

    /// Images go in their tokens' order; one whose token was removed stays
    /// out.
    #[test]
    fn images_follow_their_tokens() {
        let images = [
            Image::File(PathBuf::from("/a.png")),
            Image::File(PathBuf::from("/b.png")),
            Image::File(PathBuf::from("/c.png")),
        ];
        let (second, first) = (image_token(1), image_token(0));
        let text = format!("{} then {}", second.text(), first.text());
        let at = text.find(first.text().as_ref()).unwrap();
        let content = InputContent::new(text.clone())
            .with_token(0..second.text().len(), second.clone())
            .unwrap()
            .with_token(at..at + first.text().len(), first)
            .unwrap();
        assert_eq!(
            images_in(&content, &images),
            [images[1].clone(), images[0].clone()]
        );
        assert_eq!(second.text(), "[Image #2]");
    }

    /// A queued message comes back with its images, tokens again.
    #[test]
    fn a_queued_message_comes_back_with_its_images() {
        let shot = Image::File(PathBuf::from("/data/images/1/1.png"));
        let (content, put) = restore("see [Image #3] here", std::slice::from_ref(&shot));
        assert_eq!(content.text().as_ref(), "see [Image #1] here");
        assert_eq!(put, std::slice::from_ref(&shot));
        assert_eq!(images_in(&content, &put), std::slice::from_ref(&shot));
        // No image: the text as it was.
        let (content, put) = restore("plain", &[]);
        assert_eq!((content.text().as_ref(), put.len()), ("plain", 0));
    }
}

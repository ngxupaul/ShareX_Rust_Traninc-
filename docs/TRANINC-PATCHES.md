# TRANINC editor changes

The P3–P5 port builds on the existing GPUI editor. When merging upstream, keep the public editor entry points in sync with the following files in `crates/sharex-editor/src`.

| File | Behavior to preserve |
| --- | --- |
| `lib.rs` | Route files and capture continuations through the shared editor window. |
| `tabs.rs` | Each tab owns an EditorView and its completion callback. Tab changes release display tiles. Closing one tab must leave the other callbacks intact. The tool dialogs render a preview before committing a new document. |
| `tab_tools.rs` | Combine and Compare run on RGBA images without GPUI. The aggregate input and output limits are 120 million pixels each. Comparison counts only the overlapping area after compositing onto white. |
| `sharex-render/src/sys/windows_skia.rs` | The Windows TRANINC build uses the SkiaSharp native rasterizer for captions and number badges when the pinned DLL is beside the executable. The other renderers remain available. |
| `annotation_layers.rs` | Release effect textures when a tab goes into the background. |
| `view.rs` | Account for the tab strip in canvas coordinates, route close and cycle keys, handle quick crop and paste, and scroll while dragging. |
| `canvas_size.rs`, `overlays.rs` | Handle edge and corner dragging and the quick crop controls. |

## Toolbar integration

The host implements the optional header through `set_editor_header` in `crates/sharex-app/src/actions_toolbar.rs`. The setting `ActionsToolbarStickToEditor` defaults to false. Both the Output menu and the toolbar context menu use `actions_toolbar_output.rs`. Closing the editor or clearing the option restores the floating window. Closing the toolbar explicitly removes the header and its lifecycle callback.

Screen capture requests from the header minimize the editor. `jobs.rs` restores it on capture completion, cancellation or failure. The existing scrolling capture window uses its release callback for restoration. The P2 capture algorithm is independent of this integration.

On Windows, the floating toolbar supplies a monitor anchor when a capture opens in the editor. The platform code in `sys/windows.rs` handles moving an existing window, scaling its normal bounds and restoring maximization. Check this on two displays with different scale settings. A docked or hidden toolbar should leave the editor in place.

## Live preview and comparisons

Changing the sources, their order, a caption or a setting schedules a preview after 180 ms. Keep the generation and input checks when updating the background renderer. Closing a dialog must invalidate outstanding work. Accepting the current preview reuses the full-resolution result. Only the display copy is reduced.

Compare uses percentage tolerance, rounded to the nearest channel value with ties to even. Auto align replaces X and Y with the estimated translation. The preview uses these same values and stays valid when the fields update. Swap negates the offsets and Reset clears both offsets and auto alignment. Replacing an image resets the offsets. The recommended tolerance and area change when the width ratio crosses 1.4. The side-by-side result translates each region into its own image coordinates before drawing the boxes.

`tests/traninc` in the editor crate contains seven reference PNGs rendered with the C# TRANINC `ImageCombiner.cs` and `ImageDiff.cs` using SkiaSharp 3.119.4. The test in `src/tab_tools/reference.rs` recreates the two source images. The horizontal and vertical layouts omit titles. The comparisons use a (5, −3) offset and channel tolerance of 26. The test checks all pixels except the paired caption strip, where it checks the position and presence of both titles because font rasterizers differ.

## Verification

Run from the repository root with PowerShell 7 on Windows.

```powershell
cargo test --locked --release -p sharex-editor --lib
cargo build --locked --release -p sharex -p sharex-trigger -p sharex-native-messaging-host
.\scripts\Test-TranincTabs.ps1 -Count 1
.\scripts\Test-TranincTabs.ps1 -Count 5 -Cycles 3
.\scripts\Test-TranincTabs.ps1 -Count 5 -Cycles 10 -KeepHidden
.\scripts\Test-TranincTabs.ps1 -Count 5 -Cycles 3 -Content Noise
```

The Windows probe launches an isolated portable copy with synthetic 1920 × 1080 PNGs. It shows the editor without requesting focus, requires one window, cycles through the requested number of distinct titles and reports process memory. Compare several runs to estimate the cost of inactive tabs. Working set includes shared and cached pages.

Use `-KeepHidden` to check for growth in private bytes when posting Tab messages to a hidden window. The editor now defers tile and layer uploads until the tabbed window is visible. Keep this measurement separate from switching tabs in a visible editor.

The default flat images test compressible screens. `-Content Noise` generates seeded RGB noise to measure the fallback path for incompressible images. The numbers are process-wide samples after each cycle, including allocator and graphics caches.

## P5.3 editor behavior

The editor can compact unannotated, exclusively held images between 1 MiB and 40 million bytes on tab switches. The annotation model's `EditorDocument` exposes the original document lazily. Reading dimensions or painting the tab strip leaves compressed pixels untouched. Opening Combine or Compare can temporarily decode several sources. Closing the dialog compacts eligible inactive tabs again. Full-resolution images shared by undo snapshots or workers are retained.

Combine uses the source order to render the output and a separate selection to operate on groups. Ctrl+click toggles cards. Shift+click extends the selection. Ctrl+A selects all, Ctrl+Left and Ctrl+Right move the group, Delete removes marked cards from the strip and F2 renames one selected title when titles are enabled. An input with keyboard focus keeps its own editing shortcuts. Add files in Combine creates temporary sources. A cancelled dialog should leave the tab count and active tab unchanged.

Enlarge the preview of a Highlight, Overlay or Difference comparison. Use Next difference and the previous arrow to move through regions even when Boxes is off. The 100% view uploads only the visible part of the result. Use the wheel to pan and Shift+wheel to move horizontally. Opening a new tab always uses the entire result.

For a manual check, open two files, annotate one and cycle with Tab and Shift+Tab. Try Ctrl+drag on a canvas edge and undo. In Combine, reorder the files, select Vertical, then choose Preview. Open the result in a new tab and verify that both source tabs remain editable. In Compare, select exactly two sources, then try Highlight, Overlay and Difference. Check the result before and after enabling Auto align.

## P5.4 editor behavior

Ctrl+W, Ctrl+F4 and a middle click close one tab. Closing the window commits pending text and offers Save all, Discard all or Cancel when confirmation is required. Save all sends one image at a time through the existing save handler. It includes pending capture tasks without a file path. A failed or cancelled save leaves tabs open. Retrying skips files saved successfully. A new capture invalidates the batch so an old callback cannot close the new tab.

For an end-to-end check, open two disposable PNG files, mark a different area on each and close the window. Choose Save all. Verify the dimensions and marked areas in both files. Run the editor unit tests for cancellation during the second save and arrival of a new capture.

Compare reports both source sizes, the number of regions, changed pixels and their percentage of the overlapping area. The region threshold filters boxes independently of the pixel count. Windows captions use Segoe UI Bold and shrink to fit the column. Check the paired reference image separately because DirectWrite and SkiaSharp render glyphs differently.

For eligible opaque images that compress poorly, inactive tabs now keep three bytes per pixel. A non-opaque pixel prevents that fallback. The tests in `sharex-annotate/src/editor/document_storage.rs` verify exact RGBA restoration. The placement tests in `sharex-app/src/sys/editor_placement.rs` cover target work area limits, negative coordinates, DPI conversion and invalid metrics. Moving a live editor between displays still needs a two-monitor check.

## P5.5 editor behavior

Text follows TRANINC's regular Arial 13 default. The tabbed editor migrates unversioned text settings once and stores `TextStyleVersion` in the existing options. Font, size, weight, italics and color remain editable. New text uses left alignment and has transparent border and fill with no shadow. The pointer is an I-beam over the canvas. Existing text can still be selected and edited.

Compare initially uses the active tab as Actual. F3 or N jumps to the next region at 100%, Shift+F3 steps back and Escape returns to the controls. Open boxed pair exports side-by-side images with the selected title preset from an existing comparison. The reference PNGs cover Mitchell scaling for Compare, 2× downscaling for Combine and drop shadows on two backgrounds. Text and number badges still have rasterization differences.

Inactive annotated tabs can share a single packed bitmap with undo and redo entries that reference the same pixels. An external owner such as a snapshot worker prevents repacking until it releases the bitmap. Undo entries for distinct bitmap edits retain their own pixels. To verify the Windows save path, run `scripts/Test-TranincTabs.ps1 -Count 5 -Content Noise -Annotate -Cycles 4` and repeat with one image. The probe uses disposable files and verifies the decoded PNGs after saving. It reports process memory, which includes graphics and allocator caches.

## P5.6 caption and badge rendering

The Windows portable build includes the pinned SkiaSharp 3.119.4 native DLL and its notices. Loading is restricted to the executable directory. No C# assembly or .NET runtime is needed. This path uses Segoe UI Bold with the same metrics and compositing as the C# implementation. It works on a small crop per decoration so the rest of the pipeline can keep its original image format and memory limits. Missing or incompatible Skia falls back to DirectWrite for captions on Windows and the portable renderer elsewhere.

Run `scripts/Stage-TranincSkia.ps1 -OutputDirectory target\debug` to enable the same path in a local debug build. For pixel comparisons, build the `sharex-editor` library tests with `--no-run --message-format=json` and stage the DLL next to that command's reported test executable. Set `TRANINC_REQUIRE_SKIA=1` for the test process and run the `tab_tools::reference` tests. All 15 references are compared pixel by pixel with the DLL and the same Windows font. The portable fallback still has geometry and visibility checks.

## P5.7 monitor verification

The reference for capture-window placement is `ca94d75b0` on C# `origin/traninc/main`. A new or reused editor follows the visible floating toolbar. If it is already on that monitor, the native placement helper leaves its frame alone. The Rust open path verifies the monitor after creation as well as reuse, following the C# startup check. When a move triggers `WM_DPICHANGED`, GPUI can apply the proposed DPI scale again. The native helper rechecks the normal frame after delivery and restores the intended size on the destination monitor when they differ. The Compare inspector recomputes its source crop on viewport or DPI changes and preserves the center where the image bounds allow. Preview percentages refer to physical pixels.

Run `Test-TranincMixedDpi.ps1` with PowerShell 7 next to the portable executable, or use `scripts/Test-TranincMixedDpi.ps1 -Executable target\debug\sharex.exe` from the repository. The default probe requires two screens with different effective DPI. It moves the test toolbar between them, measures the editor's HWND, screen, frame, DPI and 100% image dimensions, and checks normal, maximized, minimized and hidden-toolbar cases. It uses local PNGs with an annotate-only task and prints the path to the isolated screenshots. Use `-StartOnHigherDpi` to reverse the normal-window move, `-InventoryOnly` to list displays or `-AllowSingleDpi` for a same-monitor run. The script prints whether mixed-DPI checks ran.

The GPUI tests simulate 100%, 125%, 150% and 200% scaling for the canvas and Compare preview. The canvas rounds the final image origin after applying the tab strip and canvas offsets. Pointer conversion keeps whole device pixels exact and preserves genuinely fractional positions. Drawing the same rectangle on the 125% and 150% monitors produced identical saved PNGs. The Win32 placement tests also cover negative screen coordinates and work-area clamping.

### Live C# reference comparison

The source probe accepts `-CSharpReference -Executable <path-to-C#-ShareX.exe>`. Pass the executable in its full build output directory. The probe copies that directory to an isolated profile and opens local synthetic PNGs through Image Editor with uploads disabled. The Rust mode sends the same PNGs through its annotate-only capture task. Run each mode twice, using `-StartOnHigherDpi` on the second run.

P5.7 and C# revision `3b518c15a` passed on the same 120 and 144 DPI displays in both directions. Both reused the editor, kept the chart at one physical pixel per image pixel, and preserved the maximized state through a move and minimize/restore. A hidden capture toolbar left the editor on its current monitor. The C# frame was 9.5–11 px right and 23.5–28.5 px below the work-area center after normal moves. Rust centered its outer frame within half a pixel. Frame dimensions differed by at most one pixel for the matching moves.

## P5.8 editable picture boards

The tabbed editor follows the board workflow in C# TRANINC revision `3b518c15a`. Paste an image, drop a file on an open image, or press **I** to add a picture. The first insertion turns the original image into an editable card and places the new card to its right. Use the placement buttons for Left, Below, Right, or Over. The File menu's **Editable picture board** option controls which insert workflow opens.

Moving or resizing keeps the page fixed. Exports crop at the page boundary. **Fit to content** fits the page to cards and markup while preserving scroll position when growing left or up. Move near a card or page reference to snap with TRANINC's `#D4537E` guides and EN/VI guide label pills (`Left edges`, `Right edges`, `Centres`, `Top edges`, `Bottom edges`, `Middles`, `Gap N px`, `Page`), hold Alt for free movement, or hold Shift to lock the movement axis. Resizing a single card shows a live readout pill (`{pct}% · {W} × {H}` plus `Same height` / `Same width` when snapped) and scaling a multi-item selection shows `{pct}%` and rounds cards to whole pixels on release. Shift-click or drag an intersecting marquee on an empty area to select multiple items (each outlined in `#378ADD`), press Ctrl+G to group or ungroup, and use arrow keys to nudge in a coalesced undo burst (1.5 s). Resize handles on a board render in `#1F7AE8` with a white ring while rotation and tail handles keep their default style.

Double-click an unrotated card or choose **Crop picture** to edit its source rectangle with Canva-style darkened exterior shade, thirds grid, white L corners, short edge bars, and a floating `Done [Enter]` / `Show all` / `Cancel [Esc]` bar. Dragging inside the frame slides the picture under a fixed crop window, and clicking outside or double-clicking inside applies the crop. Crop and layout edits preserve the source pixels and can be undone. Highlights insert above board cards and below vector markup, other source-sampling effects read the composed cards, committing text on a board returns to Select unless **Keep tool** is enabled, and whole-image operations that bake the board preserve the markup as editable annotations.

Off a board, FastStone-style quick canvas expand shows the eight `#00BFFF` edge/corner handles (hidden for Crop, CutOut, and boards), hover resize cursors, a dashed blue/orange-red preview frame while dragging, and a compact dark size and per-side delta readout (`W × H px   (side ±N)`).

Windows checks used the same two synthetic inputs on 120 and 144 DPI displays. Both editors kept the board available when moved in either direction. Rust preserved the 20 px gap when switching to **Below**. The release library suite passed 567 tests (85 `sharex-annotate`, 153 `sharex-editor`, 96 `sharex-render`, 233 `sharex-core`) with the native Skia path required for the 15 existing Combine and Compare references, and the P5.9 portable release smoke-tested at 113.9 MiB working set for a 1080p PNG with clean `-ExitShareX` shutdown.

## P2 scrolling capture

Ported from TRANINC C# `origin/traninc/main` (`3b518c15a`): `ScrollingCaptureStitcher.cs`, `ScrollingCapturePicker.cs`, `ScrollingCaptureManager.cs`, and `ScrollingCaptureWindowIntegration.cs`.

| File | Behavior to preserve |
| --- | --- |
| `sharex-capture/src/scrolling_stitcher.rs` | Safe-Rust port of `TranincStitcher` and `run_traninc`: stripe/block luma matching with vertical-line filtering, settle loop with unstable-cell marking (animations/clocks/carets), sticky header & floating bottom-button exclusion (with sidebar/menu immunity), independent-scrolling side panels (`show_panels_once` / `panel_stripes`), static-column extension (`extend_static_columns`), blank PDF page bridging with trailing-blank rollback, late-page retries, `MouseWheel -> ScrollMessage -> DownArrow` fallbacks, and EN/VI `ScrollingEndReason` notes. |
| `sharex-capture/src/sys/windows/scroll_picker.rs` | Live non-activating scrolling capture picker (`WH_MOUSE_LL` + `WH_KEYBOARD_LL` on a dedicated hook thread, four 3 px click-through `#E53935` frame windows, DPI-scaled dark hint bar). Picks windows, child controls, or dragged boxes without covering monitors or triggering browser `visibilitychange`/`focus` reloads; falls back to `sharex_region::start` with custom hint text if hooks cannot be installed. |
| `sharex-capture/src/sys/windows/input.rs`, `scrolling.rs` | Global `VK_ESCAPE` rising-edge `EscapeWatcher`, cursor-into-region placement & restore for wheel scrolling, `control_in_region` (`WindowFromPoint` + `WS_VSCROLL` ancestor walk) for `WM_VSCROLL` / scroll-to-top, and `AttachThreadInput` fallback in `activate_window`. |
| `sharex-app/src/scrolling_capture_window.rs` | Wires live picker, `run_traninc`, `EscapeWatcher`, window-less `HideWindow` mode (default `true`, stored in `ScrollingCaptureOptions.other["HideWindow"]` and toggleable in Options), and toast notifications on early stop (`DidNotLineUp`, `HeightLimit`, `CaptureFailed`). |

## P7 portable packaging and update feed

| File | Behavior to preserve |
| --- | --- |
| `sharex-app/src/update_check.rs` | Reads optional `UpdateFeed.txt` beside `sharex.exe` pointing to a TRANINC `latest.json` (`https://`, loopback `http://`, or shared/UNC folder). Never offers upstream `ShareX/ShareX-Rust` releases over TRANINC when `UpdateFeed.txt` is absent. On Windows, verifies the zip SHA-256 (pure RFC 6234 SHA-256), stages it under `%TEMP%\TRANINC-update\stage`, spawns hidden `apply-update.cmd` (`robocopy /E` without deleting `ShareX\`), and quits cleanly to apply in place. |
| `sharex-app/src/sys/windows.rs`, `actions_toolbar.rs` | `ForegroundWindowTracker` (`SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_SKIPOWNPROCESS)`): remembers the last external visible window so toolbar actions targeting the active window restore it (+150 ms repaint) instead of capturing the toolbar itself (`7bc30798c`). |
| `sharex-core/src/settings/hotkeys.rs`, `sharex-core/src/sys/mod.rs`, `sharex-app/src/analyze_image_window.rs` | FastStone-style default hotkeys (`Ctrl+PrtSc` & `Shift+PrtSc` region, `PrtSc` fullscreen, `Alt+PrtSc` active window, `Ctrl+Alt+PrtSc` scrolling capture) and unconditional `disable_upload_policy() = true` lock (also blocking AI `AnalyzeImage`) so confidential QA screenshots never leave the machine (`c37977d82`). |
| `scripts/Package-TranincPortable.ps1` | PowerShell 5.1 & 7+ script that builds release binaries (`--locked --release`), stages pinned `libSkiaSharp.dll` + notices, writes `Portable`, `Image Editor.cmd`, `VERSION.txt`, UTF-8 `Readme.txt`, optional `UpdateFeed.txt`, creates the forward-slash ZIP, verifies every file's SHA-256 and checks no personal `ShareX/` folder leaked, and emits `<bundle>.latest.json`. |

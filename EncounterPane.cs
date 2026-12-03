using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Windows.Forms;

namespace StarbondMap
{
    internal static class EncounterShortcut
    {
        internal const Keys Default = Keys.Control | Keys.Alt | Keys.D;
        internal const Keys DefaultChipo = Keys.F7;
        internal const int MessageId = 0x0312;
        private const uint Alt = 1, Control = 2, Shift = 4, NoRepeat = 0x4000;
        internal const uint ForegroundChanged = 3;
        internal delegate void WinEventCallback(IntPtr hook, uint eventType, IntPtr window, int objectId, int childId, uint thread, uint time);

        internal static bool IsValid(Keys shortcut, bool allowSingleKey = false)
        {
            if (shortcut == Keys.None) return true;
            Keys key = shortcut & Keys.KeyCode;
            Keys modifiers = shortcut & Keys.Modifiers;
            return ((modifiers & (Keys.Control | Keys.Alt)) != 0 ||
                    (allowSingleKey && modifiers == Keys.None && key != Keys.F8)) &&
                (modifiers & ~(Keys.Control | Keys.Alt | Keys.Shift)) == 0 &&
                (shortcut != (Keys.Alt | Keys.F4)) &&
                ((key >= Keys.A && key <= Keys.Z) || (key >= Keys.D0 && key <= Keys.D9) ||
                 (key >= Keys.F1 && key <= Keys.F11));
        }

        internal static string Display(Keys shortcut)
        {
            if (shortcut == Keys.None) return "已停用";
            Keys key = shortcut & Keys.KeyCode;
            return ((shortcut & Keys.Control) != 0 ? "Ctrl+" : "") +
                ((shortcut & Keys.Alt) != 0 ? "Alt+" : "") +
                ((shortcut & Keys.Shift) != 0 ? "Shift+" : "") +
                (key >= Keys.D0 && key <= Keys.D9 ? (key - Keys.D0).ToString() : key.ToString());
        }

        private static uint Modifiers(Keys shortcut)
        {
            return ((shortcut & Keys.Control) != 0 ? Control : 0u) |
                ((shortcut & Keys.Alt) != 0 ? Alt : 0u) |
                ((shortcut & Keys.Shift) != 0 ? Shift : 0u);
        }

        internal static bool Register(IntPtr window, int id, Keys shortcut)
        {
            return RegisterHotKey(window, id, Modifiers(shortcut) | NoRepeat, (uint)(shortcut & Keys.KeyCode));
        }

        internal static bool MatchesMessage(Keys shortcut, long message)
        {
            return (message & 0xffff) == Modifiers(shortcut) && (message >> 16) == (int)(shortcut & Keys.KeyCode);
        }

        [DllImport("user32.dll", ExactSpelling = true)]
        private static extern bool RegisterHotKey(IntPtr window, int id, uint modifiers, uint key);

        [DllImport("user32.dll", ExactSpelling = true)]
        internal static extern bool UnregisterHotKey(IntPtr window, int id);

        [DllImport("user32.dll", ExactSpelling = true)]
        internal static extern bool IsWindowEnabled(IntPtr window);

        [DllImport("user32.dll", ExactSpelling = true)]
        internal static extern IntPtr SetWinEventHook(uint min, uint max, IntPtr module, WinEventCallback callback, uint process, uint thread, uint flags);

        [DllImport("user32.dll", ExactSpelling = true)]
        internal static extern bool UnhookWinEvent(IntPtr hook);
    }

    internal sealed partial class MainWindow
    {
        private const int EncounterHotkeyId = 0x531, EncounterHotkeyTrialId = 0x532, ChipoHotkeyId = 0x533,
            FavoriteChipoHotkeyId = 0x534;
        private const int EncounterImageBytes = 15 * 1024 * 1024;
        private const string EncounterImageBundle = "StarbondMap.EncounterImages.zip";
        private const int EncounterImageRefreshInterval = 750;
        private readonly Panel encounterPane = new Panel(), encounterControls = new Panel(), encounterImagePane = new Panel();
        private readonly Button completeGuided = Button("完成当前点"), undo = Button("撤销本次标记"),
            encounterHotkey = Button("快捷键"), chooseEncounterImage = Button("添加图片"),
            toggleEncounterOptions = Button("更多奇遇选项");
        private readonly LinkLabel undoAutomatic = new LinkLabel { Text = "撤销上次识别", AutoSize = true, Visible = false,
            Margin = new Padding(3, 6, 8, 5), LinkColor = Theme.Teal };
        private readonly Label encounterImageName = TextLabel("", 24), encounterImageHint = TextLabel("选中地图上的奇遇可查看图片", 0);
        private readonly Label manualCompletionStatus = TextLabel("", 23);
        private readonly PictureBox encounterImage = new PictureBox { Dock = DockStyle.Fill, SizeMode = PictureBoxSizeMode.Zoom };
        private readonly string encounterImageDirectory;
        private Keys registeredEncounterHotkey, blockedEncounterHotkey;
        private int registeredGuideHotkeyId;
        private long encounterHotkeyRetryAt;
        private EncounterShortcut.WinEventCallback encounterForegroundCallback;
        private IntPtr encounterForegroundHook;
        private Encounter lastManualCompletion;
        private WikiPoint lastManualWikiPoint;
        private Encounter lastAutomaticCompletion;
        private string[] lastAutomaticReveal;
        private string shownEncounterImagePath, displayedImageMap, displayedImagePoint, displayedImageFallback;
        private string loadedLocalImagePath;
        private DateTime loadedLocalImageWriteTime;
        private long loadedLocalImageLength, nextEncounterImageCheck;
        private bool encounterImageReadFailed, encounterImageRetry, encounterOptionsOpen;

        private void BuildEncounterPane()
        {
            encounterPane.Margin = Padding.Empty;
            encounterPane.AccessibleName = "奇遇与收集";
            encounterControls.AccessibleName = "奇遇功能";
            completeGuided.Click += (s, e) => CompleteCurrentEncounter();
            undo.Click += (s, e) => UndoLastEncounterCompletion();
            undoAutomatic.LinkClicked += (s, e) => UndoLastAutomaticEncounter();
            encounterHotkey.AccessibleDescription = "设置三个探索功能共用的点位完成快捷键";
            encounterHotkey.Click += (s, e) => EditGuideHotkey();
            encounterAreaPicker.GotFocus += (s, e) => SyncEncounterHotkey();
            encounterAreaPicker.LostFocus += (s, e) => SyncEncounterHotkey();
            var restoreSaved = Button("恢复误标点位");
            restoreSaved.Click += (s, e) => ChooseSavedAutomaticEncounter();
            var actions = Row(completeGuided, undo, undoAutomatic, toggleEncounterOptions);
            actions.Name = "encounterActions";
            actions.Dock = DockStyle.Top;
            actions.TabIndex = 2;
            var options = Row(onlyAerial, markAir, encounterHotkey, register, importedButton, restoreSaved);
            options.Name = "encounterOptions";
            options.Dock = DockStyle.Top;
            options.TabIndex = 3;
            options.Visible = false;
            toggleEncounterOptions.AccessibleDescription = "展开空中、快捷键、登记、导入和恢复选项";
            toggleEncounterOptions.Click += (s, e) =>
            {
                encounterOptionsOpen = !encounterOptionsOpen;
                options.Visible = encounterOptionsOpen;
                toggleEncounterOptions.Text = encounterOptionsOpen ? "收起奇遇选项" : "更多奇遇选项";
                toggleEncounterOptions.AccessibleDescription = encounterOptionsOpen ? "收起次级操作" :
                    "展开空中、快捷键、登记、导入和恢复选项";
                ShowLayout(dockedGameBounds);
            };
            foreach (Label label in new[] { encounterHint, progressStatus, manualCompletionStatus })
            {
                label.Dock = DockStyle.Top;
                label.TextAlign = ContentAlignment.TopLeft;
                label.Visible = false;
            }
            manualCompletionStatus.AutoEllipsis = true;
            manualCompletionStatus.ForeColor = Theme.Teal;
            encounterControls.Controls.Add(progressStatus);
            encounterControls.Controls.Add(manualCompletionStatus);
            encounterControls.Controls.Add(options);
            encounterControls.Controls.Add(actions);
            encounterControls.Controls.Add(encounterHint);
            BuildEncounterGuide();
            ShowEncounterHotkey();

            encounterImagePane.AccessibleName = "奇遇图片";
            encounterImagePane.BackColor = Theme.Cream;
            encounterImagePane.Padding = new Padding(9, 5, 9, 8);
            encounterImagePane.Paint += (s, e) =>
            {
                Rectangle bounds = encounterImagePane.ClientRectangle;
                if (bounds.Width > 0 && bounds.Height > 0)
                    using (var line = new Pen(Theme.Line)) e.Graphics.DrawRectangle(line, 0, 0, bounds.Width - 1, bounds.Height - 1);
            };
            var title = TextLabel("奇遇图片", 28);
            title.AutoSize = true;
            title.Font = Theme.StrongFont;
            title.Margin = new Padding(0, 6, 7, 0);
            chooseEncounterImage.Margin = new Padding(0, 0, 0, 3);
            chooseEncounterImage.Click += (s, e) => ChooseEncounterImage();
            var imageActions = Row(title, chooseEncounterImage);
            imageActions.Dock = DockStyle.Top;
            encounterImageName.Dock = DockStyle.Top;
            encounterImageName.AutoEllipsis = true;
            encounterImageHint.Dock = DockStyle.Fill;
            encounterImageHint.TextAlign = ContentAlignment.MiddleCenter;
            encounterImage.AccessibleName = "当前奇遇图片";
            encounterImage.Visible = false;
            encounterImagePane.Controls.Add(encounterImage);
            encounterImagePane.Controls.Add(encounterImageHint);
            encounterImagePane.Controls.Add(encounterImageName);
            encounterImagePane.Controls.Add(imageActions);
            encounterPane.Controls.Add(encounterControls);
            encounterPane.Controls.Add(encounterImagePane);
        }

        private void SizeEncounterPane(int usable, int paneHeight)
        {
            int width = choosingIcon && usable >= 660 ? usable - miniPane.Width - miniPane.Margin.Horizontal - 12 : usable;
            const int gap = 14;
            bool sideBySide = width >= 720;
            int imageWidth = sideBySide ? Math.Min(360, Math.Max(210, width / 4)) : width;
            int controlsWidth = sideBySide ? width - imageWidth - gap : width;
            int columns = controlsWidth >= 840 ? 6 : controlsWidth >= 420 ? 3 : 2;
            foreach (EncounterFilterTile tile in encounterKinds)
                tile.Size = new Size(controlsWidth / columns - tile.Margin.Horizontal, 52);
            progressStatus.Height = Math.Max(Font.Height + 7, controlsWidth < 465 ? Font.Height * 2 + 4 : 26);
            encounterHint.Height = controlsWidth < 710 ? Font.Height * 2 + 4 : progressStatus.Height;
            int controlsHeight = RowHeight(encounterControls.Controls["guideOptions"], controlsWidth) +
                RowHeight(encounterControls.Controls["encounterFilterTiles"], controlsWidth) +
                RowHeight(encounterControls.Controls["encounterActions"], controlsWidth) + encounterHint.Height +
                manualCompletionStatus.Height + progressStatus.Height;
            if (encounterOptionsOpen)
                controlsHeight += RowHeight(encounterControls.Controls["encounterOptions"], controlsWidth);
            if (sideBySide)
            {
                int height = Math.Max(paneHeight, controlsHeight);
                encounterControls.SetBounds(0, 0, controlsWidth, height);
                encounterImagePane.SetBounds(controlsWidth + gap, 0, imageWidth, height);
                encounterPane.Size = new Size(width, height);
            }
            else
            {
                int imageHeight = Math.Max(150, Math.Min(280, paneHeight - controlsHeight - gap));
                encounterControls.SetBounds(0, 0, controlsWidth, controlsHeight);
                encounterImagePane.SetBounds(0, controlsHeight + gap, imageWidth, imageHeight);
                encounterPane.Size = new Size(width, encounterImagePane.Bottom);
            }
        }

        private bool CanCompleteEncounterPoint { get { return storeReady && !AccountActionRunning && !sceneChangePending; } }

        private WikiPoint CurrentGuidedEncounter()
        {
            WikiPoint target = atlas.GuideTarget;
            return MapCompletionMode && currentMap != null && CanCompleteEncounterPoint && nearbyEncounters.Checked &&
                !waitingForEncounterArea && Fresh && tracking.HasValue && atlas.Current && atlas.Player.HasValue && target != null &&
                (target.IsReferencePoint ? referencePoints : encounterPoints).Contains(target) &&
                atlas.PointShown(target) &&
                (!onlyAerial.Checked || mapTools.IsAerial(currentMap.Id, target.Id)) ? target : null;
        }

        private void ChooseSavedAutomaticEncounter()
        {
            if (!storeReady || currentMap == null || points == null)
            {
                progressStatus.Text = "地图和本机进度加载后可恢复误标点位。";
                return;
            }
            var candidates = progress.Records(currentMap.Id)
                .Where(record => record.Stage == EncounterStage.Complete && !record.IsManualCompletion)
                .Select(record => new { Record = record, Point = encounterPoints.FirstOrDefault(point => MatchesEncounterPoint(record, point)) })
                .Where(item => progress.CanRestoreAutomaticCompletion(item.Record, RecoveryKeys(item.Record, item.Point)))
                .OrderBy(item => item.Point == null ? item.Record.Label : item.Point.Name).ToArray();
            if (candidates.Length == 0)
            {
                MessageBox.Show(this, "当前地图没有可恢复的本机自动完成记录。", "恢复误标点位");
                return;
            }

            using (var dialog = new Form { Text = "恢复误标点位", StartPosition = FormStartPosition.CenterParent,
                FormBorderStyle = FormBorderStyle.Sizable, ShowInTaskbar = false, MinimizeBox = false, MaximizeBox = false,
                ClientSize = new Size(530, 340), MinimumSize = new Size(360, 250), Padding = new Padding(10) })
            {
                var hint = new Label { Text = "请确认游戏中尚未完成，再选中一条记录恢复。",
                    Dock = DockStyle.Top, Height = 30 };
                var list = new ListBox { Dock = DockStyle.Fill, HorizontalScrollbar = true, IntegralHeight = false,
                    AccessibleName = "本机自动完成记录" };
                foreach (var item in candidates)
                {
                    string name = item.Point == null ? "本机奇遇 · " + item.Record.Label : item.Point.ToString();
                    string id = item.Point == null ? item.Record.WikiPointKey ?? item.Record.Key : item.Point.Id;
                    string savedId = id == item.Record.Key ? "" : " / 存档 " + item.Record.Key;
                    list.Items.Add(name + "  [ID " + id + savedId + "]");
                }
                var restore = Button("恢复选中点位");
                restore.Enabled = false;
                restore.DialogResult = DialogResult.OK;
                var cancel = Button("取消");
                cancel.DialogResult = DialogResult.Cancel;
                var actions = Row(restore, cancel);
                actions.Dock = DockStyle.Bottom;
                actions.Height = 42;
                dialog.Controls.Add(list);
                dialog.Controls.Add(hint);
                dialog.Controls.Add(actions);
                dialog.AcceptButton = restore;
                dialog.CancelButton = cancel;
                dialog.ActiveControl = list;
                list.SelectedIndexChanged += (s, e) => restore.Enabled = list.SelectedIndex >= 0;
                if (dialog.ShowDialog(this) != DialogResult.OK || list.SelectedIndex < 0) return;
                var selected = candidates[list.SelectedIndex];
                RestoreSavedAutomaticEncounter(selected.Record, selected.Point);
            }
        }

        private void CompleteCurrentEncounter()
        {
            if (!CanCompleteEncounterPoint) return;
            WikiPoint selected = SelectedWikiEncounter();
            Encounter local = SelectedLocalEncounter();
            if (selected != null || local != null) CompleteEncounter(selected, local, true);
            else CompleteGuidedEncounter();
        }

        private void CompleteGuidedEncounter()
        {
            WikiPoint target = CurrentGuidedEncounter();
            if (target == null)
            {
                progressStatus.Text = "当前没有可完成的指引，请确认定位和奇遇筛选。";
                return;
            }
            CompleteEncounter(target, null, false);
        }

        private void UpdateEncounterActions(WikiPoint selected, Encounter local)
        {
            WikiPoint guided = CurrentGuidedEncounter();
            WikiPoint point = selected ?? guided;
            string targetName = local != null ? local.Label : point == null ? null : point.Name;
            completeGuided.Enabled = CanCompleteEncounterPoint && targetName != null;
            completeGuided.AccessibleDescription = targetName == null ? "等待可完成的点位" : "标记完成 " + targetName;
            undo.Enabled = storeReady && lastManualCompletion != null;
            string undoName = lastManualCompletion == null ? null :
                (lastManualWikiPoint == null ? lastManualCompletion.Label : lastManualWikiPoint.Name);
            undo.AccessibleDescription = undoName == null ? "暂无可撤销的手动标记" : "撤销 " + undoName;
            manualCompletionStatus.Text = undoName == null ? "" : "可撤销 · " + undoName;
            manualCompletionStatus.Visible = undoName != null;
            encounterHotkey.Enabled = mapToolsReady;
            if (local != null) ShowEncounterImage(local.MapId, local.WikiPointKey ?? local.Key, local.Label, local.Key);
            else if (point != null)
            {
                Encounter associated = atlas.Encounters.FirstOrDefault(record => record.WikiPointKey == point.Id);
                ShowEncounterImage(currentMap.Id, point.Id, point.Name, associated == null ? null : associated.Key);
            }
            else ShowEncounterImage(null, null, "", null);
        }

        private int ActiveGuideHotkeyId()
        {
            if (closing || !loaded || !mapToolsReady || mapTools.GuideHotkey == Keys.None || !IsHandleCreated || !Enabled ||
                WindowState == FormWindowState.Minimized || resizing || !EncounterShortcut.IsWindowEnabled(Handle)) return 0;
            bool appForeground = GameWindow.IsForegroundWindow(Handle);
            if (!appForeground && (game == null || !game.IsForeground || !Fresh || !tracking.HasValue || !atlas.Current ||
                !atlas.Player.HasValue)) return 0;
            bool singleKeyInApp = appForeground && (mapTools.GuideHotkey & Keys.Modifiers) == Keys.None;
            if (IsChipoSection)
            {
                if (singleKeyInApp &&
                    (chipoQuery.Focused || chipoRegion.ContainsFocus || chipoRegion.DroppedDown ||
                     chipoAreaPicker.ContainsFocus || chipoAreaPicker.DroppedDown)) return 0;
                if (CurrentCapturableSpawn() == null) return 0;
                return section == Section.FavoriteChipo ? FavoriteChipoHotkeyId : ChipoHotkeyId;
            }
            if (section != Section.Encounter || !CanCompleteEncounterPoint ||
                (singleKeyInApp && (encounterAreaPicker.ContainsFocus || encounterAreaPicker.DroppedDown))) return 0;
            return SelectedWikiEncounter() != null || SelectedLocalEncounter() != null || CurrentGuidedEncounter() != null ?
                EncounterHotkeyId : 0;
        }

        private void SyncEncounterHotkey()
        {
            int id = ActiveGuideHotkeyId();
            Keys desired = id == 0 ? Keys.None : mapTools.GuideHotkey;
            if (desired == registeredEncounterHotkey && (desired == Keys.None || id == registeredGuideHotkeyId)) return;
            ReleaseEncounterHotkey();
            bool wasBlocked = desired == blockedEncounterHotkey;
            if (desired == Keys.None || (wasBlocked && AppClock.Now < encounterHotkeyRetryAt)) return;
            if (EncounterShortcut.Register(Handle, id, desired))
            {
                registeredEncounterHotkey = desired;
                registeredGuideHotkeyId = id;
                if (!wasBlocked) return;
                blockedEncounterHotkey = Keys.None;
            }
            else
            {
                encounterHotkeyRetryAt = AppClock.Now + 1000;
                if (wasBlocked) return;
                blockedEncounterHotkey = desired;
            }
            ShowEncounterHotkey();
        }

        private void ReleaseEncounterHotkey()
        {
            if (registeredEncounterHotkey == Keys.None) return;
            if (IsHandleCreated) EncounterShortcut.UnregisterHotKey(Handle, registeredGuideHotkeyId);
            registeredEncounterHotkey = Keys.None;
            registeredGuideHotkeyId = 0;
        }

        private void WatchEncounterHotkeyForeground()
        {
            encounterForegroundCallback = (hook, type, window, obj, child, thread, time) => SyncEncounterHotkey();
            uint focus = EncounterShortcut.ForegroundChanged;
            // 回调由创建钩子的界面线程处理，失败时保留窗口轮询。
            encounterForegroundHook = EncounterShortcut.SetWinEventHook(focus, focus, IntPtr.Zero, encounterForegroundCallback, 0, 0, 0);
        }

        private void StopWatchingEncounterHotkeyForeground()
        {
            if (encounterForegroundHook == IntPtr.Zero) return;
            EncounterShortcut.UnhookWinEvent(encounterForegroundHook);
            encounterForegroundHook = IntPtr.Zero;
            encounterForegroundCallback = null;
        }

        protected override void OnHandleDestroyed(EventArgs e)
        {
            ReleaseEncounterHotkey();
            base.OnHandleDestroyed(e);
        }

        protected override void WndProc(ref Message message)
        {
            long id = message.WParam.ToInt64();
            if (message.Msg == EncounterShortcut.MessageId && (id == EncounterHotkeyId || id == ChipoHotkeyId || id == FavoriteChipoHotkeyId))
            {
                if (registeredEncounterHotkey != Keys.None && id == registeredGuideHotkeyId && id == ActiveGuideHotkeyId() &&
                    EncounterShortcut.MatchesMessage(registeredEncounterHotkey, message.LParam.ToInt64()))
                {
                    if (id == EncounterHotkeyId) CompleteCurrentEncounter();
                    else CompleteCurrentChipoSpawn();
                }
                return;
            }
            base.WndProc(ref message);
        }

        private void ShowEncounterHotkey()
        {
            Keys shortcut = mapTools.GuideHotkey;
            encounterHotkey.Text = chipoHotkey.Text = "快捷键 · " + EncounterShortcut.Display(shortcut) +
                (shortcut != Keys.None && shortcut == blockedEncounterHotkey ? "（占用）" : "");
            completeGuided.Text = completeChipoSpawn.Text = GuideCompletionLabel();
            encounterHotkey.Enabled = chipoHotkey.Enabled = mapToolsReady;
            if (loaded && (section == Section.Encounter || IsChipoSection)) ShowLayout(dockedGameBounds);
        }

        private string GuideCompletionLabel()
        {
            Keys shortcut = mapTools.GuideHotkey;
            if (shortcut == Keys.None) return "完成当前点";
            if (shortcut == blockedEncounterHotkey) return "完成当前点（键被占用）";
            return "完成当前点 · " + EncounterShortcut.Display(shortcut);
        }

        private void EditGuideHotkey()
        {
            if (!mapToolsReady) return;
            Keys original = mapTools.GuideHotkey;
            Keys candidate = original;
            ReleaseEncounterHotkey();
            using (var dialog = SmallDialog("完成当前点快捷键", 395, 155))
            {
                var instructions = TextLabel("三个探索功能共用此键。支持单键及 Ctrl 或 Alt 组合键，F8 单键用于停止扫描。", 40);
                instructions.SetBounds(12, 10, 365, 40);
                var input = new TextBox { ReadOnly = true, ImeMode = ImeMode.Disable,
                    Text = EncounterShortcut.Display(candidate), AccessibleName = "新快捷键" };
                input.SetBounds(12, 52, 245, 28);
                var clear = Button("停用");
                clear.Location = new Point(270, 49);
                var notice = TextLabel("", 23);
                notice.SetBounds(12, 83, 365, 23);
                input.PreviewKeyDown += (s, e) =>
                {
                    if (e.KeyCode != Keys.Tab && e.KeyCode != Keys.Escape && e.KeyCode != Keys.Enter) e.IsInputKey = true;
                };
                input.KeyDown += (s, e) =>
                {
                    if (e.KeyCode == Keys.ControlKey || e.KeyCode == Keys.Menu || e.KeyCode == Keys.ShiftKey) return;
                    e.SuppressKeyPress = true;
                    if (!EncounterShortcut.IsValid(e.KeyData, true))
                    {
                        notice.Text = "这个组合不能用，请试另一个。";
                        return;
                    }
                    candidate = e.KeyData;
                    input.Text = EncounterShortcut.Display(candidate);
                    notice.Text = "";
                };
                clear.Click += (s, e) =>
                {
                    candidate = Keys.None;
                    input.Text = EncounterShortcut.Display(candidate);
                    notice.Text = "";
                    input.Focus();
                };
                dialog.Controls.AddRange(new Control[] { instructions, input, clear, notice });
                dialog.ActiveControl = input;
                Button save = AddDialogButtons(dialog);
                save.DialogResult = DialogResult.None;
                save.Click += (s, e) =>
                {
                    if (candidate != original && !TrySaveGuideHotkey(candidate, notice)) return;
                    dialog.DialogResult = DialogResult.OK;
                };
                dialog.ShowDialog(this);
            }
            SyncEncounterHotkey();
        }

        private bool TrySaveGuideHotkey(Keys candidate, Label notice)
        {
            if (candidate != Keys.None)
            {
                if (!EncounterShortcut.Register(Handle, EncounterHotkeyTrialId, candidate))
                {
                    notice.Text = "这个快捷键已被占用，请试另一个。";
                    return false;
                }
                EncounterShortcut.UnregisterHotKey(Handle, EncounterHotkeyTrialId);
            }
            try
            {
                mapTools.SetGuideHotkey(candidate);
            }
            catch (Exception error)
            {
                notice.Text = "保存失败。可再试一次。";
                progressStatus.Text = "快捷键保存失败。" + error.Message;
                return false;
            }
            ReleaseEncounterHotkey();
            blockedEncounterHotkey = Keys.None;
            encounterHotkeyRetryAt = 0;
            ShowEncounterHotkey();
            return true;
        }

        private string EncounterImagePath(string map, string pointKey)
        {
            return Path.Combine(encounterImageDirectory, map, EncounterImageFileName(pointKey));
        }

        private static string EncounterImageFileName(string pointKey)
        {
            using (var sha = SHA256.Create())
            {
                string key = BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(pointKey))).Replace("-", "");
                return key + ".img";
            }
        }

        private void ShowEncounterImage(string map, string key, string name, string fallbackKey)
        {
            chooseEncounterImage.Enabled = key != null;
            if (map == displayedImageMap && key == displayedImagePoint && fallbackKey == displayedImageFallback) return;
            displayedImageMap = map;
            displayedImagePoint = key;
            displayedImageFallback = fallbackKey;
            shownEncounterImagePath = key == null ? null : EncounterImagePath(map, key);
            encounterImageName.Text = name;
            encounterImageName.AccessibleName = encounterImageName.Text;
            if (key != null) RefreshEncounterImage(true);
            else
            {
                SetEncounterImage(null);
                encounterImageReadFailed = false;
                encounterImageRetry = false;
                chooseEncounterImage.Text = "添加图片";
                encounterImageHint.Text = "选中地图上的奇遇可查看图片";
            }
        }

        private void RefreshEncounterImage(bool force)
        {
            long now = AppClock.Now;
            if (shownEncounterImagePath == null || (!force && (section != Section.Encounter || now < nextEncounterImageCheck))) return;
            nextEncounterImageCheck = now + EncounterImageRefreshInterval;
            var local = new FileInfo(shownEncounterImagePath);
            if (!local.Exists && displayedImageFallback != null && displayedImageFallback != displayedImagePoint)
                local = new FileInfo(EncounterImagePath(displayedImageMap, displayedImageFallback));
            string localPath = local.Exists ? local.FullName : null;
            DateTime writeTime = localPath == null ? DateTime.MinValue : local.LastWriteTimeUtc;
            long length = localPath == null ? 0 : local.Length;
            bool sameFile = localPath == loadedLocalImagePath && writeTime == loadedLocalImageWriteTime &&
                length == loadedLocalImageLength;
            if (!force && sameFile && !encounterImageRetry) return;
            loadedLocalImagePath = localPath;
            loadedLocalImageWriteTime = writeTime;
            loadedLocalImageLength = length;

            Bitmap image = null;
            bool reportError = force || !sameFile || !encounterImageReadFailed;
            encounterImageReadFailed = false;
            encounterImageRetry = false;
            encounterImageHint.Text = "这个奇遇还没有图片";
            try
            {
                if (localPath != null)
                {
                    try
                    {
                        byte[] bytes;
                        image = ReadEncounterImage(localPath, out bytes);
                    }
                    catch (Exception error)
                    {
                        if (!IsEncounterImageError(error)) throw;
                        encounterImageReadFailed = true;
                        encounterImageRetry = error is IOException && !(error is InvalidDataException);
                        if (encounterImageRetry) nextEncounterImageCheck = now + 3000;
                        encounterImageHint.Text = "图片无法读取，可重新添加";
                        if (reportError) System.Diagnostics.Trace.TraceWarning("奇遇图片无法读取。{0}", error.Message);
                    }
                }
                if (image == null) image = ReadBundledEncounterImage(displayedImageMap, displayedImagePoint);
            }
            catch (Exception error)
            {
                if (!IsEncounterImageError(error)) throw;
                encounterImageReadFailed = true;
                encounterImageHint.Text = "图片无法读取，可重新添加";
                System.Diagnostics.Trace.TraceWarning("奇遇图片无法读取。{0}", error.Message);
            }
            chooseEncounterImage.Text = image != null || localPath != null ? "更换图片" : "添加图片";
            SetEncounterImage(image);
        }

        private static Bitmap ReadBundledEncounterImage(string map, string point)
        {
            using (Stream stream = typeof(MainWindow).Assembly.GetManifestResourceStream(EncounterImageBundle))
            {
                if (stream == null) return null;
                using (var archive = new ZipArchive(stream, ZipArchiveMode.Read))
                {
                    ZipArchiveEntry entry = archive.GetEntry(map + "/" + EncounterImageFileName(point));
                    if (entry == null) return null;
                    if (entry.Length > EncounterImageBytes) throw new InvalidDataException("内置图片超过大小限制。");
                    using (Stream input = entry.Open())
                        return DecodeEncounterImage(WikiClient.ReadLimited(input, EncounterImageBytes, System.Threading.CancellationToken.None));
                }
            }
        }

        private void SetEncounterImage(Bitmap image)
        {
            Image previous = encounterImage.Image;
            encounterImage.Image = image;
            encounterImage.Visible = image != null;
            encounterImageHint.Visible = image == null;
            if (previous != null) previous.Dispose();
        }

        private void ChooseEncounterImage()
        {
            string destination = shownEncounterImagePath, name = encounterImageName.Text;
            if (!MapCompletionMode || destination == null) return;
            using (var chooser = new OpenFileDialog { Filter = "奇遇图片 (*.png;*.jpg;*.jpeg)|*.png;*.jpg;*.jpeg",
                Title = (chooseEncounterImage.Text == "更换图片" ? "更换「" : "添加「") + name + "」的图片" })
            {
                if (chooser.ShowDialog(this) != DialogResult.OK) return;
                Bitmap image = null;
                try
                {
                    byte[] bytes;
                    image = ReadEncounterImage(chooser.FileName, out bytes);
                    SaveEncounterImage(destination, bytes);
                    if (shownEncounterImagePath == destination)
                    {
                        SetEncounterImage(image);
                        image = null;
                        encounterImageReadFailed = false;
                        chooseEncounterImage.Text = "更换图片";
                    }
                    progressStatus.Text = "已保存奇遇图片 · " + name;
                }
                catch (Exception error)
                {
                    if (!IsEncounterImageError(error)) throw;
                    progressStatus.Text = "奇遇图片添加失败。" + error.Message;
                }
                finally { if (image != null) image.Dispose(); }
            }
        }

        private static bool IsEncounterImageError(Exception error)
        {
            return error is IOException || error is InvalidDataException || error is UnauthorizedAccessException ||
                error is ArgumentException || error is ExternalException || error is OutOfMemoryException;
        }

        private static Bitmap ReadEncounterImage(string path, out byte[] bytes)
        {
            using (FileStream file = File.Open(path, FileMode.Open, FileAccess.Read, FileShare.Read | FileShare.Delete))
            {
                if (file.Length > EncounterImageBytes) throw new InvalidDataException("请选择 15 MB 以内的 PNG 或 JPG。");
                bytes = WikiClient.ReadLimited(file, EncounterImageBytes, System.Threading.CancellationToken.None);
            }
            return DecodeEncounterImage(bytes);
        }

        private static Bitmap DecodeEncounterImage(byte[] bytes)
        {
            using (var stream = new MemoryStream(bytes, false))
            using (Image image = Image.FromStream(stream, false, false))
            {
                if (!image.RawFormat.Equals(ImageFormat.Png) && !image.RawFormat.Equals(ImageFormat.Jpeg))
                    throw new InvalidDataException("图片格式需要是 PNG 或 JPG。");
                if ((long)image.Width * image.Height > 16000000)
                    throw new InvalidDataException("图片尺寸太大，请选择 1600 万像素以内的图片。");
                return new Bitmap(image);
            }
        }

        private static void SaveEncounterImage(string destination, byte[] data)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(destination));
            string temp = destination + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                using (var file = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                {
                    file.Write(data, 0, data.Length);
                    file.Flush(true);
                }
                if (File.Exists(destination)) File.Replace(temp, destination, null);
                else File.Move(temp, destination);
            }
            finally { if (File.Exists(temp)) File.Delete(temp); }
        }
    }
}

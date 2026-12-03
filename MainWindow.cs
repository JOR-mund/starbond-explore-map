using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace StarbondMap
{
    internal sealed partial class MainWindow : Form
    {
        private const long FrameLimit = 1450;
        private const int TrackingInterval = 90, EncounterInterval = 220, StatusInterval = 300;
        private const int HeadingHoldTime = 360, TrackingGuideInterval = 180;
        private const long StablePoseTime = 720, HistoryTime = 12000, NearbyLocationLifetime = 12000;
        private const int MaximumHistoryFrames = 150;
        private const int StableFrames = 3;
        private const int AstraxiomEncounterRadius = 42;
        private const string CaptureIdleStatus = "未开始定位 · 请选择使用的功能";
        private const string SceneLoadingStatus = "识别到加载画面，等待新小地图";
        private enum Section { Map, Locate, Encounter, Chipo, FavoriteChipo, Information }
        private sealed class FrameLink
        {
            internal readonly MiniFrame Frame;
            internal readonly Similarity? ToPrevious;
            internal long LastSeen;
            internal FrameLink(MiniFrame frame, Similarity? toPrevious) { Frame = frame; ToPrevious = toPrevious; LastSeen = frame.Tick; }
        }

        private sealed class RegionMatch
        {
            internal readonly MapDefinition Map;
            internal readonly AbsoluteMatch Fix;
            internal readonly TeleportAnchor Anchor;
            internal RegionMatch(MapDefinition map, AbsoluteMatch fix, TeleportAnchor anchor) { Map = map; Fix = fix; Anchor = anchor; }
        }

        private sealed class EncounterSighting
        {
            internal readonly Disappearance Loss = new Disappearance();
            internal readonly PointF Location;
            internal readonly int Radius;
            internal PointF Expected;
            internal Similarity Fit;
            internal byte[] Template;
            internal bool PassedPlayer;

            internal EncounterSighting(PointF location, int radius) { Location = location; Radius = radius; }
        }

        private readonly AtlasView atlas = new AtlasView();
        private readonly MiniMapView mini = new MiniMapView();
        private readonly Panel side = new Panel(), header = new Panel(), operations = new Panel();
        private readonly Panel mapSurface = new Panel { Dock = DockStyle.Fill, BackColor = Theme.PaleTeal };
        private readonly TableLayoutPanel navigation = new TableLayoutPanel();
        private readonly FlowLayoutPanel tools = new FlowLayoutPanel(), statusStrip = new FlowLayoutPanel(), mapPane = new FlowLayoutPanel();
        private readonly Panel miniPane = new Panel();
        private readonly FlowLayoutPanel trackingPane = new FlowLayoutPanel();
        private readonly ComboBox maps = Combo("Wiki 地图"), anchors = Combo("Wiki 传送锚点");
        private readonly CheckBox autoRegion = ToolCheck("自动切区", true);
        private readonly Label gameStatus = TextLabel("等待连接游戏", 17), wikiStatus = TextLabel("正在读取 Wiki", 18);
        private readonly Label locationStatus = TextLabel(CaptureIdleStatus, 21), actionStatus = TextLabel("", 57), progressStatus = TextLabel("", 42);
        private readonly Label mapSelection = TextLabel("", 28), encounterHint = TextLabel("", 32);
        private readonly CheckBox showReading = ToolCheck("阅读物"), showFixedChests = ToolCheck("固定宝箱");
        private readonly Label gameBay = new GameDockLabel { Text = "游戏窗口停靠位，16:9 自动适应。在「地图」中选择「连接游戏」" };
        private readonly Label workspaceTitle = TextLabel("星原探索地图", 39);
        private readonly Label atlasCaption = new MapCaption(), atlasTarget = new MapCaption();
        private readonly Button zoomIn = Button("+"), zoomOut = Button("−"), centerAtlas = Button("居中");
        private readonly Button completeOnMap = Button("标记已完成");
        private readonly Button connect = Button("连接游戏"), automatic = Button("自动重定位"), startCalibration = Button("手动校准"),
            applyCalibration = Button("应用校准"), anchorReset = Button("用锚点重置"), register = Button("登记奇遇"),
            importedButton = Button("导入进度"), expandMap = Button("展开地图");
        private readonly System.Windows.Forms.Timer pulse = new System.Windows.Forms.Timer { Interval = TrackingInterval };
        private readonly System.Windows.Forms.Timer windowPulse = new System.Windows.Forms.Timer { Interval = 80 };
        private readonly Dictionary<string, PointF> lastLocations = new Dictionary<string, PointF>(StringComparer.Ordinal);
        private readonly ConcurrentDictionary<string, TeleportAnchor[]> teleportIndex = new ConcurrentDictionary<string, TeleportAnchor[]>(StringComparer.Ordinal);
        private readonly Dictionary<WikiFeature, MinimapGlyph> minimapGlyphs = new Dictionary<WikiFeature, MinimapGlyph>();
        private readonly Dictionary<string, EncounterSighting> encounterSightings = new Dictionary<string, EncounterSighting>(StringComparer.Ordinal);
        private HashSet<string> previousChallengeChecks = new HashSet<string>(StringComparer.Ordinal);
        private readonly List<FrameLink> recent = new List<FrameLink>();
        private readonly List<Landmark> landmarks = new List<Landmark>();
        private readonly ProgressStore progress;
        private readonly CaptureQueue captures = new CaptureQueue();
        private readonly WindowMinimizeLink windowPair = new WindowMinimizeLink();
        private Button[] sectionButtons;
        private Section section;

        private GameWindow game;
        private bool captureEnabled;
        private bool closing, storeReady, assigningMaps, gameUnavailable, catalogVerified;
        private bool loaded, layoutPending, arranging, resizing;
        private bool windowsSuspended, gameWasForeground;
        private bool expandedMap, centerOnMapOpening;
        private bool mapCompletionSelection;
        private string mapCompletionError;
        private Rectangle dockedGameBounds;
        private long lastSuccessfulCapture, lastReliableFrame, lastEncounterScan, lastStatusUpdate, stableSince;
        private long lastHeadingTick, lastTrackingGuide;
        private MapDefinition currentMap;
        private MapRaster raster;
        private WikiPoint[] points;
        private WikiPoint[] encounterPoints = new WikiPoint[0];
        private WikiPoint[] referencePoints = new WikiPoint[0];
        private WikiPoint chosen, anchor;
        private TeleportAnchor[] teleportAnchors = new TeleportAnchor[0];
        private TeleportAnchor automaticAnchor;
        private RegionMatch regionEntry;
        private string rasterStatus = "", pointsStatus = "", catalogStatus = "", trackingStatus = "等待定位";
        private CancellationTokenSource catalogLoad, mapLoad, search;
        private MiniFrame latest, calibrationFrame;
        private PointF? waitingLandmark;
        private Similarity? tracking;
        private int stable, settledSamples;
        private bool choosingIcon, missedMotion, sceneChangePending;
        private long nextSearch, nextRegionSearch;

        internal MainWindow(string storePath)
        {
            encounterKinds = new[]
            {
                new EncounterFilterTile("解谜", WikiFeature.ChipoPuzzle), new EncounterFilterTile("挑战", WikiFeature.ExplorationChallenge),
                new EncounterFilterTile("乌咪", WikiFeature.Umi), new EncounterFilterTile("星律", WikiFeature.Astraxiom),
                encounterFixedChests, encounterReading
            };
            progress = new ProgressStore(storePath);
            mapTools = new MapToolState(Path.Combine(Path.GetDirectoryName(Path.GetFullPath(storePath)), "map-tools.json"));
            encounterImageDirectory = Path.Combine(Path.GetDirectoryName(Path.GetFullPath(storePath)), "奇遇图片");
            Text = "星原探索地图";
            BackColor = Theme.Mist;
            ForeColor = Theme.Ink;
            Font = new Font("Microsoft YaHei UI", 10f);
            FormBorderStyle = FormBorderStyle.Sizable;
            StartPosition = FormStartPosition.Manual;
            MinimumSize = new Size(500, 430);
            AutoScaleMode = AutoScaleMode.None;
            KeyPreview = true;
            BuildUi();
            pulse.Tick += (s, e) => Pulse();
            windowPulse.Tick += (s, e) =>
            {
                WatchWindows();
                SyncEncounterHotkey();
                RefreshEncounterImage(false);
            };
            liveRewardTimer.Tick += (s, e) => ReadLiveRewardFrame();
            Resize += (s, e) => QueueLayout();
            Move += (s, e) => QueueLayout();
            gameStatus.TextChanged += (s, e) =>
            {
                gameStatus.AccessibleDescription = null;
                chipoDetails.SetToolTip(gameStatus, null);
                MeasureStatus();
            };
            locationStatus.TextChanged += (s, e) => MeasureStatus();
            wikiStatus.TextChanged += (s, e) => MeasureStatus();
            encounterAreaProgress.TextChanged += (s, e) => MeasureStatus();
            chipoSummary.TextChanged += (s, e) => MeasureStatus();
            actionStatus.TextChanged += (s, e) =>
            {
                actionStatus.Visible = actionStatus.Text.Length != 0;
                UpdateEncounterHint();
            };
            encounterHint.TextChanged += (s, e) => encounterHint.Visible = encounterHint.Text.Length != 0;
            progressStatus.TextChanged += (s, e) => progressStatus.Visible = progressStatus.Text.Length != 0;
            mapSelection.TextChanged += (s, e) => mapSelection.Visible = mapSelection.Text.Length != 0;
            KeyDown += (s, e) =>
            {
                if (e.KeyCode != Keys.Escape) return;
                if (pickingAir) SetAirMarking(false);
                else if (calibrationFrame != null || choosingIcon) CancelChoice();
                else if (mapCompletionSelection)
                {
                    ClearMapSelection();
                    e.SuppressKeyPress = true;
                }
            };
        }

        private static Label TextLabel(string text, int height)
        {
            return new Label { Text = text, Height = height, ForeColor = Theme.SoftInk, UseMnemonic = false, TextAlign = ContentAlignment.MiddleLeft };
        }

        private static ComboBox Combo(string label)
        {
            return new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList, AccessibleName = label, IntegralHeight = false,
                DropDownHeight = 280, BackColor = Color.White, ForeColor = Theme.Ink, FlatStyle = FlatStyle.Flat };
        }

        private static Button Button(string text)
        {
            var button = new MapButton
            {
                Text = text, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, MinimumSize = new Size(52, 30),
                Padding = new Padding(7, 0, 7, 0), Margin = new Padding(0, 0, 7, 5), FlatStyle = FlatStyle.Flat,
                BackColor = Theme.Cream, ForeColor = Theme.Ink, UseVisualStyleBackColor = false, Cursor = Cursors.Hand
            };
            return button;
        }

        private static FlowLayoutPanel Row(params Control[] controls)
        {
            var row = new FlowLayoutPanel { FlowDirection = FlowDirection.LeftToRight, AutoSize = true, WrapContents = true, Margin = Padding.Empty };
            row.Controls.AddRange(controls);
            return row;
        }

        private void BuildUi()
        {
            var reload = Button("重读 Wiki");
            connect.Click += (s, e) => Connect(moveToGameDesktop: true);
            reload.Click += (s, e) => RefreshWiki();
            importedButton.Click += (s, e) => Import();
            maps.Width = 138;
            maps.Margin = new Padding(0, 2, 8, 5);
            maps.SelectedIndexChanged += (s, e) => { if (!assigningMaps) OpenMap(maps.SelectedItem as MapDefinition); };

            header.Dock = DockStyle.Top;
            header.BackColor = Theme.Mist;
            header.Paint += (s, e) => BottomBorder(header, e.Graphics);
            sectionButtons = new[] { Button("地图"), Button("定位"), Button("奇遇与收集"), Button("图鉴与星结"), Button("收藏与刷新点") };
            sectionButtons[0].Click += (s, e) => SelectSection(Section.Map);
            sectionButtons[1].Click += (s, e) => { SelectSection(Section.Locate); StartLiveCapture(); };
            sectionButtons[2].Click += (s, e) => OpenMapSearch(Section.Encounter);
            sectionButtons[3].Click += (s, e) => OpenMapSearch(Section.Chipo);
            sectionButtons[4].Click += (s, e) => OpenMapSearch(Section.FavoriteChipo);
            chipoDetails.SetToolTip(sectionButtons[2], "寻找奇遇和收集点");
            chipoDetails.SetToolTip(sectionButtons[3], "补图鉴和追踪星结奖励");
            chipoDetails.SetToolTip(sectionButtons[4], "收藏奇波与刷新点指引");
            expandMap.Click += (s, e) =>
            {
                expandedMap = !expandedMap;
                expandMap.Text = expandedMap ? "返回并排" : "展开地图";
                Arrange();
            };
            navigation.Dock = DockStyle.Fill;
            navigation.Margin = Padding.Empty;
            navigation.GrowStyle = TableLayoutPanelGrowStyle.FixedSize;
            foreach (Button item in sectionButtons)
            {
                item.Dock = DockStyle.Fill;
                item.AutoSize = false;
                item.MinimumSize = Size.Empty;
                item.Margin = new Padding(0, 2, 5, 5);
                item.Font = Theme.StrongFont;
                item.AccessibleRole = AccessibleRole.PageTab;
            }
            ((MapButton)sectionButtons[0]).Artwork = () => atlas.FeatureIcon(WikiFeature.StarNode);
            ((MapButton)sectionButtons[1]).Artwork = () => atlas.FeatureIcon(WikiFeature.TeleportPortal);
            header.Controls.Add(navigation);
            BuildAccountRow();
            var titleBar = new Panel { Dock = DockStyle.Top, Height = 39, BackColor = Theme.Mist };
            workspaceTitle.Dock = DockStyle.Fill;
            workspaceTitle.Font = Theme.TitleFont;
            workspaceTitle.ForeColor = Theme.Ink;
            workspaceTitle.AutoEllipsis = true;
            expandMap.Dock = DockStyle.Right;
            expandMap.AutoSize = false;
            expandMap.Width = 94;
            titleBar.Controls.Add(workspaceTitle);
            titleBar.Controls.Add(expandMap);
            header.Controls.Add(titleBar);

            var showPoints = ToolCheck("Wiki 点位");
            showPoints.CheckedChanged += (s, e) => { atlas.ShowWikiPoints = showPoints.Checked; atlas.Invalidate(); };
            LinkReferenceFilter(showReading, encounterReading);
            LinkReferenceFilter(showFixedChests, encounterFixedChests);
            mapPane.Size = new Size(530, 245);
            mapPane.AutoScroll = true;
            mapPane.WrapContents = true;
            mapPane.Margin = Padding.Empty;
            var mapSources = Row(maps, connect, reload);
            mapSources.Name = "mapSources";
            mapSources.Margin = new Padding(0, 0, 14, 0);
            var mapActions = Row(autoRegion, showPoints, showReading, showFixedChests);
            mapActions.Name = "mapActions";
            mapPane.Controls.AddRange(new Control[] { mapSources, mapActions, mapSelection });
            mapPane.SetFlowBreak(mapActions, true);
            mapSelection.Visible = false;

            side.BackColor = Theme.Line;
            side.Padding = new Padding(0, 0, 1, 0);
            mapSurface.Controls.Add(atlas);
            side.Controls.Add(mapSurface);
            side.Controls.Add(header);
            mapSurface.Resize += (s, e) => atlas.Bounds = mapSurface.ClientRectangle;
            atlas.Bounds = mapSurface.ClientRectangle;
            atlas.Picked += PickMap;
            BuildMapChrome();

            tools.BackColor = Theme.Paper;
            tools.AutoScroll = true;
            tools.WrapContents = true;
            tools.Padding = new Padding(15, 10, 10, 8);
            tools.Dock = DockStyle.Fill;
            miniPane.Size = new Size(214, 242);
            miniPane.Margin = new Padding(0, 0, 12, 0);
            mini.Dock = DockStyle.Fill;
            miniPane.Controls.Add(mini);
            mini.Picked += PickMini;

            trackingPane.Size = new Size(530, 245);
            trackingPane.Margin = new Padding(0, 0, 12, 0);
            trackingPane.FlowDirection = FlowDirection.TopDown;
            trackingPane.WrapContents = false;
            trackingPane.AutoScroll = true;
            var locateRow = Row(automatic, startCalibration, applyCalibration);
            locateRow.Name = "locateRow";
            trackingPane.Controls.Add(locateRow);
            anchors.Width = 250;
            anchors.Margin = new Padding(0, 2, 8, 5);
            anchors.SelectedIndexChanged += (s, e) => EnableActions();
            var anchorRow = Row(anchors, anchorReset);
            anchorRow.Name = "anchorRow";
            trackingPane.Controls.Add(anchorRow);
            actionStatus.Width = 404;
            actionStatus.TextAlign = ContentAlignment.TopLeft;
            actionStatus.Visible = false;
            trackingPane.Controls.Add(actionStatus);
            automatic.Click += (s, e) => RestartSearch(null);
            startCalibration.Click += (s, e) => { if (calibrationFrame == null) BeginCalibration(); else CancelChoice(); };
            applyCalibration.Click += (s, e) => UseCalibration();
            anchorReset.Click += (s, e) => { WikiPoint target = anchors.SelectedItem as WikiPoint; if (target != null) RestartSearch(target); };
            register.Click += (s, e) => ToggleRegister();

            BuildEncounterPane();
            BuildChipoPane();
            BuildInformationPane();
            tools.Controls.AddRange(new Control[] { mapPane, miniPane, trackingPane, encounterPane, chipoPane, informationPane });
            statusStrip.BackColor = Theme.Mist;
            statusStrip.Padding = new Padding(15, 9, 8, 7);
            statusStrip.WrapContents = true;
            statusStrip.Dock = DockStyle.Top;
            statusStrip.Paint += (s, e) => BottomBorder(statusStrip, e.Graphics);
            gameStatus.Font = Theme.StrongFont;
            gameStatus.ForeColor = Theme.Teal;
            foreach (Label status in new[] { gameStatus, encounterAreaProgress, chipoSummary, locationStatus, wikiStatus })
            {
                status.AutoSize = true;
                status.Margin = new Padding(0, 0, 18, 1);
                statusStrip.Controls.Add(status);
            }
            operations.BackColor = Theme.Paper;
            operations.Padding = new Padding(0, 0, 0, 1);
            operations.Paint += (s, e) => BottomBorder(operations, e.Graphics);
            operations.Controls.Add(tools);
            operations.Controls.Add(statusStrip);
            gameBay.BackColor = Theme.Canvas;
            gameBay.Visible = false;
            Controls.Add(side);
            Controls.Add(operations);
            Controls.Add(gameBay);
            ArrangeHeader();
            SelectSection(Section.Map);
            EnableActions();
        }

        private void ArrangeHeader()
        {
            bool compact = expandedMap || side.Height < 540;
            if (navigation.Controls.Count == 0)
            {
                navigation.SuspendLayout();
                navigation.ColumnCount = 6;
                navigation.RowCount = 2;
                for (int i = 0; i < 6; i++) navigation.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100f / 6));
                for (int i = 0; i < 2; i++) navigation.RowStyles.Add(new RowStyle(SizeType.Percent, 50));
                for (int i = 0; i < sectionButtons.Length; i++)
                {
                    bool utility = i < 2;
                    navigation.Controls.Add(sectionButtons[i], utility ? i * 3 : (i - 2) * 2, utility ? 0 : 1);
                    navigation.SetColumnSpan(sectionButtons[i], utility ? 3 : 2);
                }
                navigation.ResumeLayout(true);
            }
            header.Padding = compact ? new Padding(10, 6, 6, 4) : new Padding(15, 12, 11, 8);
            Control title = workspaceTitle.Parent;
            title.Height = compact ? 31 : 41;
            accountStatus.Visible = !compact;
            bool showAccountCards = !expandedMap;
            accountLevels.Visible = accountCommands.Visible = showAccountCards;
            accountLevels.Height = compact ? 39 : 59;
            accountCommands.Height = compact ? 33 : 38;
            header.Height = header.Padding.Vertical + title.Height + (compact ? 0 : accountStatus.Height) +
                (showAccountCards ? accountLevels.Height + accountCommands.Height : 0) + (compact ? 68 : 109);
        }

        private void BuildMapChrome()
        {
            foreach (Label label in new[] { atlasCaption, atlasTarget })
            {
                label.BackColor = Color.FromArgb(26, 53, 66);
                label.ForeColor = Theme.Text;
                label.Padding = new Padding(9, 0, 8, 0);
                label.AutoEllipsis = true;
                label.TextAlign = ContentAlignment.MiddleLeft;
                label.UseMnemonic = false;
                atlas.Controls.Add(label);
            }
            atlasCaption.Font = Theme.StrongFont;
            atlasTarget.Font = Theme.DetailFont;
            atlasCaption.Text = "Wiki 地图";
            atlasTarget.Visible = false;
            zoomIn.AccessibleName = "放大地图";
            zoomOut.AccessibleName = "缩小地图";
            centerAtlas.AccessibleName = "回到角色";
            zoomIn.Click += (s, e) => atlas.Zoom(1.27);
            zoomOut.Click += (s, e) => atlas.Zoom(1 / 1.27);
            centerAtlas.Click += (s, e) => atlas.CenterAtPlayer();
            foreach (Button control in new[] { zoomIn, zoomOut, centerAtlas })
            {
                control.AutoSize = false;
                control.MinimumSize = Size.Empty;
                control.BackColor = Theme.Paper;
                atlas.Controls.Add(control);
            }
            completeOnMap.AutoSize = false;
            completeOnMap.MinimumSize = Size.Empty;
            completeOnMap.Font = Theme.StrongFont;
            completeOnMap.Visible = false;
            completeOnMap.Click += (s, e) => CompleteMapEncounter();
            atlas.Controls.Add(completeOnMap);
            atlas.Resize += (s, e) => ArrangeMapChrome();
            atlas.FeatureIconsChanged += (s, e) =>
            {
                navigation.Invalidate(true);
                foreach (EncounterFilterTile tile in encounterKinds) tile.Invalidate();
            };
            ArrangeMapChrome();
        }

        private void ArrangeMapChrome()
        {
            int standardButton = Math.Max(43, TextRenderer.MeasureText(centerAtlas.Text, centerAtlas.Font).Width + 8);
            bool compact = atlas.Height < 55 + 3 * (standardButton + 4);
            int inset = compact ? 6 : 12;
            int button = standardButton;
            int firstRow = compact ? inset : 53;
            int right = atlas.ClientSize.Width - inset - button;
            int captionWidth = atlas.ClientSize.Width - inset * 2 - (compact ? 3 * (button + 4) : 0);
            atlasCaption.SetBounds(inset, inset, Math.Max(1, captionWidth), compact ? 30 : 34);
            zoomIn.SetBounds(right - (compact ? 2 * (button + 4) : 0), firstRow, button, button);
            zoomOut.SetBounds(right - (compact ? button + 4 : 0), firstRow + (compact ? 0 : button + 4), button, button);
            centerAtlas.SetBounds(right, firstRow + (compact ? 0 : 2 * (button + 4)), button, button);
            UpdateMapTarget();
        }

        private bool MapCompletionMode
        {
            get { return section == Section.Encounter && !pickingAir && !choosingIcon && calibrationFrame == null; }
        }

        private WikiPoint SelectedWikiEncounter()
        {
            return mapCompletionSelection && MapCompletionMode && currentMap != null && chosen != null && chosen.FeatureLabel != null &&
                atlas.Selected == chosen && (chosen.IsReferencePoint ? referencePoints : encounterPoints).Contains(chosen) &&
                atlas.PointShown(chosen) ? chosen : null;
        }

        private Encounter SelectedLocalEncounter()
        {
            Encounter record = atlas.SelectedLocal;
            return mapCompletionSelection && MapCompletionMode && currentMap != null && record != null && record.MapId == currentMap.Id &&
                atlas.Encounters.Contains(record) && atlas.ShowsLocalEncounter(record) ? record : null;
        }

        private void ShowMapChrome()
        {
            string name = currentMap == null ? "Wiki 地图" : currentMap.Name;
            ExplorationArea area = IsChipoSection ? ActiveChipoArea : displayedEncounterArea;
            if (area != null) name += " · " + area.Name;
            atlasCaption.Text = name;
            UpdateMapTarget();
            centerAtlas.Enabled = atlas.Player.HasValue;
        }

        private void UpdateMapTarget()
        {
            WikiPoint selected = SelectedWikiEncounter();
            Encounter local = SelectedLocalEncounter();
            UpdateEncounterActions(selected, local);
            bool showingCompletion = selected != null || local != null;
            if (!showingCompletion)
            {
                mapCompletionSelection = false;
                mapCompletionError = null;
            }
            if (showingCompletion)
            {
                string name = selected == null ? local.Label : selected.ToString();
                atlasTarget.Text = mapCompletionError == null ? name : mapCompletionError + " · " + name;
                completeOnMap.AccessibleDescription = CanCompleteEncounterPoint ? "手动完成 " + atlasTarget.Text :
                    "当前无法标记点位";
            }
            else if (chosen != null && chosen.IsReferencePoint && atlas.PointShown(chosen))
                atlasTarget.Text = chosen.ToString();
            else
            {
                WikiPoint target = atlas.GuideTarget;
                int spawn = IsChipoSection && target != null ? Array.IndexOf(RemainingChipoSpawns(), target) : -1;
                atlasTarget.Text = target == null ? "" : (spawn >= 0 ? "目标 " + (spawn + 1) + " · " + chosenChipo.Name : target.Name) +
                    (atlas.Current && atlas.Player.HasValue ? " · 直线指引" : " · 目标点位");
            }

            int inset = atlasCaption.Left, height = Math.Max(32, Font.Height + 10), gap = 6;
            int top = Math.Max(0, atlas.ClientSize.Height - height - inset);
            int wholeWidth = Math.Max(1, atlas.ClientSize.Width - inset * 2);
            int desiredButton = showingCompletion ? Math.Max(90, completeOnMap.GetPreferredSize(Size.Empty).Width) : 0;
            bool overlapsTitle = showingCompletion && top < atlasCaption.Bottom;
            bool overlapsZoom = showingCompletion && top < centerAtlas.Bottom && zoomIn.Top < top + height;
            int widthBeforeZoom = Math.Max(0, zoomIn.Left - inset - gap);
            bool reserveZoom = !overlapsZoom || widthBeforeZoom >= desiredButton;
            int available = overlapsZoom && reserveZoom ? widthBeforeZoom : wholeWidth;
            int buttonWidth = Math.Min(desiredButton, available);
            int labelWidth = Math.Min(310, showingCompletion ? available - buttonWidth - gap : wholeWidth);
            if (showingCompletion && labelWidth < 50) labelWidth = 0;
            atlasTarget.SetBounds(inset, top, Math.Max(1, labelWidth), height);
            completeOnMap.SetBounds(inset + (labelWidth > 0 ? labelWidth + gap : 0), top, buttonWidth, height);
            atlasCaption.Visible = !overlapsTitle;
            zoomIn.Visible = zoomOut.Visible = centerAtlas.Visible = reserveZoom;
            atlasTarget.Visible = atlasTarget.Text.Length != 0 && (showingCompletion ? labelWidth > 0 : atlas.ClientSize.Height >= 110);
            completeOnMap.Enabled = showingCompletion && CanCompleteEncounterPoint;
            completeOnMap.Visible = showingCompletion;
        }

        private void SelectSection(Section selected)
        {
            bool showChipo = selected == Section.Chipo || selected == Section.FavoriteChipo;
            if (selected != Section.Information) StopAccountAction();
            if (section != selected && (calibrationFrame != null || choosingIcon)) CancelChoice();
            if (section != selected && pickingAir) SetAirMarking(false);
            if (section != selected)
            {
                actionStatus.Text = "";
                atlas.SelectedLocal = null;
                mapCompletionSelection = false;
                if (showChipo) chosen = atlas.Selected = null;
                chipoPreviewMap = null;
                browseSelectedChipo = false;
                tools.AutoScrollPosition = Point.Empty;
            }
            bool changedChipoLayout = IsChipoSection != showChipo;
            section = selected;
            if (!IsMapSearch) centerOnMapOpening = false;
            bool returnToDock = expandedMap && !IsMapSearch;
            if (returnToDock)
            {
                expandedMap = false;
                expandMap.Text = "展开地图";
            }
            UpdateMapVisibility();
            for (int i = 0; i < sectionButtons.Length; i++)
            {
                ((MapButton)sectionButtons[i]).Selected = (Section)i == section;
                sectionButtons[i].Invalidate();
                sectionButtons[i].AccessibleDescription = (Section)i == section ? "当前功能" : "切换功能";
            }
            mapPane.Visible = selected == Section.Map;
            miniPane.Visible = selected == Section.Locate || (selected == Section.Encounter && choosingIcon);
            trackingPane.Visible = selected == Section.Locate;
            encounterPane.Visible = selected == Section.Encounter;
            chipoPane.Visible = showChipo;
            chipoPane.AccessibleName = selected == Section.FavoriteChipo ? "收藏与刷新点" : "图鉴与星结";
            chipoRescan.Visible = chipoSupplement.Visible = selected == Section.Chipo;
            favoriteChiposOnly.Visible = selected == Section.Chipo;
            informationPane.Visible = selected == Section.Information;
            encounterAreaProgress.Visible = selected == Section.Encounter;
            chipoSummary.Visible = showChipo;
            UpdateStatusVisibility();
            if (returnToDock || (changedChipoLayout && game != null && !game.DockedBounds.IsEmpty)) Arrange();
            else if (loaded) ShowLayout(dockedGameBounds);
            ShowAerialMarkers();
            UpdateMapGuide();
            UpdateEncounterHint();
            SyncEncounterHotkey();
        }

        private bool IsChipoSection { get { return section == Section.Chipo || section == Section.FavoriteChipo; } }
        private bool IsMapSearch { get { return section == Section.Encounter || IsChipoSection; } }

        private void OpenMapSearch(Section selected)
        {
            bool changed = section != selected;
            SelectSection(selected);
            if (changed && IsChipoSection) ApplyChipoPageFilters();
            centerOnMapOpening = true;
            StartLiveCapture();
            CenterOpenedMap();
            if (IsChipoSection) OpenChipoCatalog();
        }

        private void CenterOpenedMap()
        {
            if (!centerOnMapOpening || !IsMapSearch || !SourceReady || !Fresh || !tracking.HasValue ||
                !atlas.Current || !atlas.Player.HasValue) return;
            centerOnMapOpening = false;
            atlas.FinishPlayerMotion();
            atlas.CenterAt(atlas.Player.Value);
        }

        private void LinkReferenceFilter(CheckBox mapFilter, CheckBox encounterFilter)
        {
            mapFilter.CheckedChanged += (s, e) => encounterFilter.Checked = mapFilter.Checked;
            encounterFilter.CheckedChanged += (s, e) =>
            {
                mapFilter.Checked = encounterFilter.Checked;
                UpdateMapVisibility();
            };
        }

        private void UpdateMapVisibility()
        {
            bool browseReferences = !choosingIcon && (section == Section.Map || section == Section.Encounter);
            atlas.ShowReading = browseReferences && showReading.Checked;
            atlas.ShowFixedChests = browseReferences && showFixedChests.Checked;
            if (chosen != null && chosen.IsReferencePoint && !atlas.PointShown(chosen)) ClearMapSelection();
            atlas.Visible = IsMapSearch || calibrationFrame != null || atlas.ShowReading || atlas.ShowFixedChests;
            expandMap.Visible = IsMapSearch;
            atlas.Invalidate();
        }

        private void UpdateStatusVisibility()
        {
            bool summary = section == Section.Encounter || IsChipoSection;
            wikiStatus.Visible = !summary || !SourceReady;
            locationStatus.Visible = !summary || (captureEnabled && !tracking.HasValue);
            MeasureStatus();
        }

        private void UpdateEncounterHint()
        {
            if (section != Section.Encounter) return;
            if (actionStatus.Text.Length != 0)
            {
                WikiPoint target = CurrentGuidedEncounter();
                string guide = target == null ? encounterGuideText : "当前指引 · " + target.Name;
                encounterHint.Text = nearbyEncounters.Checked && mapCompletionSelection && !string.IsNullOrEmpty(guide) ?
                    guide + "    " + actionStatus.Text : actionStatus.Text;
            }
            else encounterHint.Text = nearbyEncounters.Checked ? encounterGuideText : "定位稳定后自动识别奇遇，已完成的标点会隐藏。";
        }

        private static void BottomBorder(Control control, Graphics graphics)
        {
            if (control.Width <= 0 || control.Height <= 0) return;
            using (var line = new Pen(Theme.Line)) graphics.DrawLine(line, 0, control.Height - 1, control.Width, control.Height - 1);
        }

        protected override void OnLoad(EventArgs e)
        {
            base.OnLoad(e);
            try
            {
                string warning = progress.Load();
                storeReady = true;
                if (warning != null) progressStatus.Text = warning;
            }
            catch (Exception error) { progressStatus.Text = "本机存档读取失败，写入已暂停。" + error.Message; }
            LoadMapTools();
            atlas.RequestFeatureIcons();
            loaded = true;
            Connect(true);
            RefreshWiki();
            pulse.Start();
            windowPulse.Start();
            liveRewardTimer.Start();
            OpenChipoCatalog();
            WatchEncounterHotkeyForeground();
        }

        protected override void OnActivated(EventArgs e)
        {
            base.OnActivated(e);
            QueueLayout();
            SyncEncounterHotkey();
        }

        protected override void OnDeactivate(EventArgs e)
        {
            base.OnDeactivate(e);
            SyncEncounterHotkey();
        }

        protected override async void OnShown(EventArgs e)
        {
            base.OnShown(e);
            await EnsureRecognitionReady();
        }

        private void StartLiveCapture()
        {
            bool minimized;
            if (game == null || !game.TryGetMinimized(out minimized)) Connect();
            if (game == null || captureEnabled) return;
            captureEnabled = true;
            ResetFrames("等待小地图画面");
        }

        private void Connect(bool initial = false, bool moveToGameDesktop = false)
        {
            string status;
            bool gameMinimized;
            bool minimized = game != null && game.TryGetMinimized(out gameMinimized) && gameMinimized;
            if (game == null || (!minimized && !game.Available(out status)))
            {
                if (game != null) game.Restore();
                game = GameWindow.Find(out status);
                captureEnabled = false;
                lastReliableFrame = 0;
                sceneChangePending = false;
                gameStatus.Text = status;
            }
            ResetFrames("等待小地图画面");
            minimized = game != null && game.TryGetMinimized(out gameMinimized) && gameMinimized;
            gameUnavailable = false;
            gameWasForeground = false;
            windowsSuspended = false;
            windowPair.Reset(minimized);
            if (initial)
            {
                Rectangle area = game == null ? Screen.FromPoint(Cursor.Position).WorkingArea : game.WorkArea;
                Bounds = InitialBounds(area);
            }
            bool moveFailed = moveToGameDesktop && game != null && !game.SharesDesktop(Handle) &&
                !game.MoveCompanionToGameDesktop(Handle);
            Arrange();
            if (moveFailed) gameStatus.Text = "请在 Windows 任务视图中把地图和游戏放到同一桌面。";
            EnableActions();
        }

        internal static Rectangle InitialBounds(Rectangle area)
        {
            return Rectangle.Inflate(area, -24, -24);
        }

        private void QueueLayout()
        {
            if (!loaded || !IsHandleCreated || layoutPending || closing) return;
            layoutPending = true;
            BeginInvoke((MethodInvoker)delegate
            {
                layoutPending = false;
                Arrange();
            });
        }

        protected override void OnResizeBegin(EventArgs e)
        {
            resizing = true;
            Arrange();
            base.OnResizeBegin(e);
        }

        protected override void OnResizeEnd(EventArgs e)
        {
            base.OnResizeEnd(e);
            resizing = false;
            Arrange();
        }

        private void Arrange()
        {
            if (!loaded || closing || arranging) return;
            arranging = true;
            try
            {
                if (resizing || WindowState == FormWindowState.Minimized)
                {
                    if (resizing && game != null && !game.DockedBounds.IsEmpty) game.Restore();
                    if (latest != null || captures.Busy) ResetFrames(resizing ? "窗口调整中，定位暂停" : "应用已最小化，定位暂停");
                    if (resizing) ShowLayout(Rectangle.Empty);
                    return;
                }
                bool gameMinimized;
                if (game != null && game.TryGetMinimized(out gameMinimized) && gameMinimized)
                {
                    gameStatus.Text = "等待游戏窗口恢复";
                    ShowLayout(Rectangle.Empty);
                    return;
                }
                if (expandedMap)
                {
                    if (game != null && !game.DockedBounds.IsEmpty) game.Restore();
                    if (game != null) gameStatus.Text = "地图已展开";
                    ShowLayout(Rectangle.Empty);
                    return;
                }
                if (game == null)
                {
                    connect.Text = "连接游戏";
                }
                else if (game.SharesDesktop(Handle))
                {
                    connect.Text = "连接游戏";
                    Rectangle bounds = RectangleToScreen(ClientRectangle);
                    ShowDockStatus(IsChipoSection ? game.Dock(bounds, 300) : game.Dock(bounds));
                }
                else
                {
                    connect.Text = "移到游戏桌面";
                    game.Restore();
                    gameStatus.Text = "游戏在另一个 Windows 桌面。地图仍可定位。";
                }
                ShowLayout(game == null ? Rectangle.Empty : game.DockedBounds);
            }
            finally { arranging = false; }
        }

        private void ShowDockStatus(string status)
        {
            const string connected = "游戏已停靠";
            if (IsChipoSection && status.StartsWith(connected + " · ", StringComparison.Ordinal))
            {
                gameStatus.Text = connected;
                gameStatus.AccessibleDescription = status;
                chipoDetails.SetToolTip(gameStatus, status);
            }
            else gameStatus.Text = status;
        }

        private void ShowLayout(Rectangle gameOnScreen)
        {
            if (ClientSize.Width <= 0 || ClientSize.Height <= 0) return;
            atlas.SetExpanded(expandedMap);
            dockedGameBounds = gameOnScreen;
            Rectangle gameArea = gameOnScreen.IsEmpty ? Rectangle.Empty : RectangleToClient(gameOnScreen);
            bool above = !gameArea.IsEmpty && gameArea.Top >= Font.Height + 74;
            int placeholderWidth = Math.Min(ClientSize.Width * 72 / 100, Math.Max(0, ClientSize.Height - 180) * 16 / 9);
            bool reserveGameBay = !expandedMap && gameArea.IsEmpty && ClientSize.Width >= 1180 && ClientSize.Height >= 680 &&
                placeholderWidth >= ClientSize.Width / 2;
            gameBay.Visible = reserveGameBay;
            if (expandedMap)
            {
                const int minimumExpandedAtlas = 160;
                ArrangeHeader();
                int desiredHeight = IsChipoSection ? 270 :
                    section == Section.Encounter || section == Section.Information ? 218 : 170;
                int available = Math.Max(0, ClientSize.Height - header.Height - minimumExpandedAtlas);
                int toolsHeight = Math.Min(Math.Min(desiredHeight, ClientSize.Height / 2), available);
                operations.Bounds = new Rectangle(0, 0, ClientSize.Width, toolsHeight);
                side.Bounds = new Rectangle(0, toolsHeight, ClientSize.Width, ClientSize.Height - toolsHeight);
            }
            else if (above)
            {
                side.Bounds = new Rectangle(0, 0, gameArea.Left, ClientSize.Height);
                operations.Bounds = new Rectangle(gameArea.Left, 0, ClientSize.Width - gameArea.Left, gameArea.Top);
            }
            else if (!gameArea.IsEmpty)
            {
                int atlasHeight = Math.Max(360, ClientSize.Height - 290);
                side.Bounds = new Rectangle(0, 0, gameArea.Left, atlasHeight);
                operations.Bounds = new Rectangle(0, atlasHeight, gameArea.Left, ClientSize.Height - atlasHeight);
            }
            else if (reserveGameBay)
            {
                int sideWidth = ClientSize.Width - placeholderWidth;
                int upperHeight = ClientSize.Height - (int)Math.Round(placeholderWidth * 9 / 16.0);
                side.Bounds = new Rectangle(0, 0, sideWidth, ClientSize.Height);
                operations.Bounds = new Rectangle(sideWidth, 0, ClientSize.Width - sideWidth, upperHeight);
                gameBay.Bounds = new Rectangle(sideWidth, upperHeight, ClientSize.Width - sideWidth, ClientSize.Height - upperHeight);
            }
            else if (ClientSize.Width >= 930)
            {
                int aside = Math.Min(478, Math.Max(285, ClientSize.Width / 2));
                side.Bounds = new Rectangle(0, 0, ClientSize.Width - aside, ClientSize.Height);
                operations.Bounds = new Rectangle(side.Width, 0, aside, ClientSize.Height);
            }
            else
            {
                int maximum = section == Section.Encounter || IsChipoSection || section == Section.Information ? 255 : 200;
                int height = Math.Min(maximum, Math.Max(140, ClientSize.Height - 244));
                side.Bounds = new Rectangle(0, 0, ClientSize.Width, ClientSize.Height - height);
                operations.Bounds = new Rectangle(0, side.Height, ClientSize.Width, height);
            }
            if (!expandedMap) ArrangeHeader();
            MeasureStatus();
            int usable = Math.Max(165, operations.Width - tools.Padding.Horizontal - 22);
            int paneHeight = Math.Max(92, operations.Height - statusStrip.Height - tools.Padding.Vertical - 1);
            mapPane.Size = new Size(Math.Min(900, usable), paneHeight);
            mapSelection.Width = mapPane.Width - 12;
            mapPane.Controls["mapSources"].MaximumSize = new Size(mapPane.Width, 0);
            mapPane.Controls["mapActions"].MaximumSize = new Size(mapPane.Width, 0);
            int miniHeight = Math.Min(210, paneHeight);
            miniPane.Size = new Size(Math.Min(Math.Min(214, usable), miniHeight + 6), miniHeight);
            int trackingWidth = usable >= 480 ? usable - miniPane.Width - miniPane.Margin.Horizontal : usable;
            trackingPane.Size = new Size(Math.Min(530, trackingWidth), Math.Min(225, paneHeight));
            SizeMapTools(usable, paneHeight);
            trackingPane.Controls["locateRow"].MaximumSize = new Size(trackingPane.Width, 0);
            trackingPane.Controls["anchorRow"].MaximumSize = new Size(trackingPane.Width, 0);
            actionStatus.Width = trackingPane.Width - 8;
            anchors.Width = Math.Min(250, trackingPane.Width - 125);
        }

        private void MeasureStatus()
        {
            int width = operations.ClientSize.Width;
            if (width <= statusStrip.Padding.Horizontal + 20) return;
            foreach (Control label in statusStrip.Controls)
                label.MaximumSize = new Size(width - statusStrip.Padding.Horizontal - label.Margin.Horizontal, 0);
            statusStrip.Height = statusStrip.GetPreferredSize(new Size(width, 0)).Height;
        }

        private async void RefreshWiki()
        {
            string selectedId = currentMap == null ? WikiClient.MapIds[0] : currentMap.Id;
            Cancel(ref catalogLoad);
            Cancel(ref mapLoad);
            catalogVerified = false;
            maps.Enabled = false;
            catalogStatus = "正在读取 Wiki 公测 " + WikiClient.Version + " 配置…";
            ResetFrames("等待 Wiki 同版本配置");
            catalogLoad = new CancellationTokenSource();
            CancellationToken token = catalogLoad.Token;
            try
            {
                MapDefinition[] result = await Task.Run(() => WikiClient.LoadCatalog(token), token);
                if (closing || token.IsCancellationRequested) return;
                assigningMaps = true;
                maps.Items.Clear();
                maps.Items.AddRange(result);
                maps.SelectedItem = result.FirstOrDefault(item => item.Id == selectedId) ?? result[0];
                assigningMaps = false;
                catalogVerified = true;
                catalogStatus = "";
                maps.Enabled = true;
                OpenMap(maps.SelectedItem as MapDefinition);
            }
            catch (OperationCanceledException) { }
            catch (Exception error)
            {
                if (closing || token.IsCancellationRequested) return;
                catalogStatus = "Wiki 配置不可用。" + error.Message;
                LoseFix("Wiki 配置不可用，定位暂停");
            }
        }

        private void OpenMap(MapDefinition map)
        {
            Cancel(ref mapLoad);
            CancelChoice();
            sceneChangePending = false;
            ResetFrames("等待 Wiki 同版本底图及点位");
            currentMap = map;
            lastReliableFrame = 0;
            points = null;
            SetEncounterAreas(MapPointSet.NoAreas);
            encounterPoints = new WikiPoint[0];
            referencePoints = new WikiPoint[0];
            teleportAnchors = new TeleportAnchor[0];
            regionEntry = null;
            pointsStatus = "正在读取点位";
            rasterStatus = "正在读取底图";
            chosen = anchor = null;
            mapCompletionSelection = false;
            mapSelection.Text = "";
            atlas.SetAnchorMarker(null);
            atlas.Selected = null;
            atlas.SelectedLocal = null;
            atlas.Points = new WikiPoint[0];
            atlas.Player = null;
            atlas.Follow = true;
            anchors.Items.Clear();
            mapLoad = new CancellationTokenSource();
            atlas.SetMap(map, mapLoad.Token);
            if (raster != null) { raster.Dispose(); raster = null; }
            RefreshEncounterProgress();
            ShowAerialMarkers();
            UpdateChipoSpawns();
            RefreshChipoList();
            if (map == null || BrowseSelectedChipoRegion()) return;
            PointF previous;
            if (lastLocations.TryGetValue(map.Id, out previous)) atlas.Fix(previous, 2.25, false);
            ShowState();
            LoadPoints(map, mapLoad.Token);
            LoadRaster(map, mapLoad.Token);
        }

        private async void LoadPoints(MapDefinition map, CancellationToken token)
        {
            try
            {
                MapPointSet data = await Task.Run(() => WikiClient.LoadMapPoints(map, token), token);
                if (closing || token.IsCancellationRequested) return;
                WikiPoint[] loaded = data.Points;
                points = loaded;
                encounterPoints = loaded.Where(p => p.Feature != WikiFeature.None).ToArray();
                referencePoints = loaded.Where(p => p.IsReferencePoint).ToArray();
                SetEncounterAreas(data.Areas);
                teleportAnchors = TeleportAnchor.Build(loaded);
                teleportIndex[map.Id] = teleportAnchors;
                atlas.Points = points;
                anchors.Items.AddRange(points.Where(p => p.IsAnchor).OrderBy(p => p.Type != "star_node").ThenBy(p => p.Name).Cast<object>().ToArray());
                pointsStatus = points.Length + " 个 Wiki 点位";
                if (BrowseSelectedChipoRegion()) return;
                RefreshEncounterProgress();
                ShowAerialMarkers();
                UpdateChipoSpawns();
                RefreshChipoList();
            }
            catch (OperationCanceledException) { return; }
            catch (Exception error)
            {
                if (closing || token.IsCancellationRequested) return;
                pointsStatus = "点位读取失败。" + error.Message;
                LoseFix("Wiki 点位无法验证，定位暂停");
            }
            ShowState();
        }

        private async void LoadRaster(MapDefinition map, CancellationToken token)
        {
            try
            {
                MapRaster loaded = await Task.Run(() => WikiClient.LoadRaster(map, token), token);
                if (closing || token.IsCancellationRequested) { loaded.Dispose(); return; }
                raster = loaded;
                atlas.SetRaster(raster);
                rasterStatus = raster.MissingTiles == 0 ? "Wiki 底图已载入" : "底图缺少 " + raster.MissingTiles + " 张概览瓦片";
                CenterChipoPreview();
            }
            catch (OperationCanceledException) { return; }
            catch (Exception error)
            {
                if (closing || token.IsCancellationRequested) return;
                rasterStatus = "底图读取失败。" + error.Message;
                LoseFix("Wiki 底图不可用，定位暂停");
            }
            ShowState();
        }

        private bool SourceReady { get { return catalogVerified && currentMap != null && points != null && raster != null; } }
        private bool Fresh { get { return !gameUnavailable && !windowsSuspended && !missedMotion && latest != null && latest.Usable && AppClock.Now - lastSuccessfulCapture <= FrameLimit; } }

        private void WatchWindows()
        {
            if (!loaded || closing || game == null) return;
            bool gameMinimized;
            if (!game.TryGetMinimized(out gameMinimized))
            {
                bool reopenMap = windowsSuspended && WindowState == FormWindowState.Minimized;
                game.Restore();
                game = null;
                captureEnabled = false;
                lastReliableFrame = 0;
                sceneChangePending = false;
                windowPair.Reset();
                windowsSuspended = gameWasForeground = false;
                gameStatus.Text = "游戏窗口已关闭，请重新连接。";
                ResetFrames("游戏画面失联");
                if (reopenMap) GameWindow.SetMinimized(Handle, false);
                QueueLayout();
                return;
            }

            bool mapMinimized = WindowState == FormWindowState.Minimized;
            bool foreground = game.IsForeground;
            if (foreground && activeScanner != null && GameWindow.ScanStopPressed) StopAccountAction();
            bool suspended = mapMinimized || gameMinimized;
            bool resumed = windowsSuspended && !suspended;
            bool raiseMap = !suspended && foreground && (!gameWasForeground || resumed);
            bool sameDesktop = !((mapMinimized != gameMinimized) || windowPair.Pending || raiseMap) || game.SharesDesktop(Handle);
            long now = AppClock.Now;
            if (sameDesktop)
            {
                WindowMinimizeLink.Change change = windowPair.Observe(mapMinimized, gameMinimized, now);
                if (change.Target != PairedWindow.None)
                {
                    bool accepted = change.Target == PairedWindow.Game ? game.SetMinimized(change.Minimized) : GameWindow.SetMinimized(Handle, change.Minimized);
                    if (!accepted) windowPair.Failed(now);
                }
            }
            else windowPair.Reset(mapMinimized && gameMinimized);

            if (!windowsSuspended && suspended) ResetFrames("窗口已最小化，定位暂停");
            windowsSuspended = suspended;
            if (resumed) Arrange();
            if (!mapMinimized && gameMinimized)
            {
                if (!dockedGameBounds.IsEmpty) ShowLayout(Rectangle.Empty);
                gameStatus.Text = !sameDesktop ? "游戏在另一 Windows 桌面且已最小化" :
                    windowPair.Delayed(now) ? "等待另一窗口响应同步请求" : "正在同步游戏窗口";
            }
            if (raiseMap)
            {
                if (sameDesktop) game.BringCompanionForward(Handle);
                else if (!game.DockedBounds.IsEmpty) Arrange();
            }
            gameWasForeground = foreground;
        }

        private void Pulse()
        {
            if (game == null || closing || resizing || windowsSuspended || WindowState == FormWindowState.Minimized) return;
            bool gameMinimized;
            if (game.TryGetMinimized(out gameMinimized) && gameMinimized) return;
            string reason;
            if (!game.Available(out reason))
            {
                if (gameUnavailable) return;
                gameUnavailable = true;
                game.Restore();
                gameStatus.Text = reason;
                ResetFrames("游戏画面失联");
                ShowLayout(Rectangle.Empty);
                return;
            }
            if (gameUnavailable)
            {
                gameUnavailable = false;
                Arrange();
            }
            else if (!game.DockedBounds.IsEmpty)
            {
                bool inPosition = game.IsDocked();
                bool pairInForeground = Form.ActiveForm == this || game.IsForeground;
                if (!inPosition || (pairInForeground && !game.KeepDockVisible()))
                {
                    game.Restore();
                    gameStatus.Text = inPosition ? GameWindow.DockLayerUnavailable : "游戏窗口已移开。点「连接游戏」可重新停靠。";
                    ResetFrames("等待重新读取小地图");
                    ShowLayout(Rectangle.Empty);
                }
            }
            if (!captureEnabled || AccountActionRunning) return;
            long now = AppClock.Now;
            if (captures.Overdue(now) || (latest != null && now - lastSuccessfulCapture > FrameLimit))
            {
                ResetFrames("读取小地图画面超时，等待新的采集");
            }
            if (!captures.Busy)
            {
                CaptureQueue.Request request = captures.Start(game.Identity, now + FrameLimit);
                if (request != null) ReadFrame(game, request);
                else if (trackingStatus != "等待读取释放，游戏窗口可能无响应") LoseFix("等待读取释放，游戏窗口可能无响应");
            }
            TryAutomatic();
        }

        private async void ReadFrame(GameWindow attached, CaptureQueue.Request request)
        {
            MiniFrame previous = latest;
            long previousTick = missedMotion ? lastReliableFrame : lastSuccessfulCapture;
            FrameLink reading = null;
            Action acceptCrop = null;
            string error = null;
            try
            {
                reading = await Task.Run(() =>
                {
                    MiniFrame frame = attached.Capture(request, out acceptCrop);
                    Similarity? motion = previous != null && previous.CaptureGeometry == frame.CaptureGeometry &&
                        previousTick != 0 && frame.Tick > previousTick &&
                        frame.Tick - previousTick <= FrameLimit && previous.ImageHash != frame.ImageHash ?
                        FrameMatcher.Find(previous, frame) : null;
                    return new FrameLink(frame, motion);
                });
            }
            catch (Exception ex) { error = ex.Message; }
            long now = AppClock.Now;
            bool current = captures.Finish(request, now);
            if (!current || !captureEnabled || AccountActionRunning || closing || game != attached || windowsSuspended || WindowState == FormWindowState.Minimized) return;
            bool gameMinimized;
            if (!attached.TryGetMinimized(out gameMinimized) || gameMinimized) return;
            if (error != null)
            {
                ResetFrames(error);
                return;
            }
            acceptCrop();
            AcceptFrame(reading.Frame, reading.ToPrevious);
        }

        private void AcceptFrame(MiniFrame frame, Similarity? motion)
        {
            if (!frame.LoadingScreen && latest != null && latest.CaptureGeometry != frame.CaptureGeometry)
            {
                ResetFrames("小地图截取已校正，正在重新定位");
                motion = null;
            }
            long previousTick = missedMotion ? lastReliableFrame : lastSuccessfulCapture;
            long elapsed = previousTick == 0 ? FrameLimit + 1 : frame.Tick - previousTick;
            bool continuous = elapsed > 0 && elapsed <= FrameLimit;
            if (!continuous) motion = null;
            lastSuccessfulCapture = frame.Tick;
            if (frame.LoadingScreen || (sceneChangePending && !frame.Usable))
            {
                WaitForNewScene();
                return;
            }
            if (latest != null && latest.ImageHash == frame.ImageHash)
            {
                missedMotion = false;
                if (recent.Count != 0) recent[recent.Count - 1].LastSeen = frame.Tick;
                if (calibrationFrame == null) mini.SetFrame(frame.Usable ? latest : null);
                if (continuous && tracking.HasValue && frame.Usable)
                {
                    lastReliableFrame = frame.Tick;
                    UpdateTrackedHeading(frame, tracking.Value, true);
                    ObserveStability(true, frame.Tick);
                    CenterOpenedMap();
                    ScanEncounters(frame);
                    UpdateTrackingGuide(frame.Tick);
                    EnableActions();
                }
                else
                {
                    ClearTrackedHeading();
                    ObserveStability(false, frame.Tick);
                    ResetMinimapObservations();
                }
                return;
            }

            if (SourceReady && tracking.HasValue && frame.Usable && continuous && !motion.HasValue && !missedMotion)
            {
                // 下一帧仍与上次定位成功的画面配准。
                missedMotion = true;
                if (frame.Tick - lastHeadingTick > HeadingHoldTime) ClearTrackedHeading();
                ObserveStability(false, frame.Tick);
                ResetMinimapObservations();
                EnableActions();
                return;
            }
            missedMotion = false;
            latest = frame;
            if (calibrationFrame == null) mini.SetFrame(frame.Usable ? frame : null);
            recent.Add(new FrameLink(frame, motion));
            if (recent.Count > MaximumHistoryFrames) recent.RemoveAt(0);
            while (recent.Count > 1 && frame.Tick - recent[0].LastSeen > HistoryTime) recent.RemoveAt(0);
            if (!frame.Usable)
            {
                LoseFix("小地图画面不清晰，等待有效画面");
                return;
            }
            if (SourceReady && tracking.HasValue)
            {
                if (!motion.HasValue) LoseFix("局部配准失效，正在重找当前画面");
                else
                {
                    Similarity next = tracking.Value.After(motion.Value);
                    PointF at = next.Apply(MiniFrame.Center);
                    if (!Calibration.InsideMap(at, currentMap.Size)) LoseFix("画面与当前 Wiki 地图范围不符");
                    else
                    {
                        double interval = Math.Max(TrackingInterval, Math.Min(360, elapsed)) / 360.0;
                        bool settled = Similarity.Distance(motion.Value.Apply(MiniFrame.Center), MiniFrame.Center) <= 12 * interval &&
                            Math.Abs(motion.Value.Angle) < .11 * interval;
                        ObserveStability(settled, frame.Tick);
                        UseFix(next, true);
                        ScanEncounters(frame);
                    }
                }
            }
            if (frame.Tick - lastStatusUpdate >= StatusInterval || lastStatusUpdate == 0)
            {
                lastStatusUpdate = frame.Tick;
                ShowState();
            }
            TryAutomatic();
        }

        private void WaitForNewScene()
        {
            if (sceneChangePending && latest == null && trackingStatus == SceneLoadingStatus) return;
            sceneChangePending = true;
            Cancel(ref search);
            latest = null;
            regionEntry = null;
            recent.Clear();
            lastReliableFrame = 0;
            nextSearch = nextRegionSearch = 0;
            if (calibrationFrame != null || choosingIcon) CancelChoice();
            mini.SetFrame(null);
            LoseFix(SceneLoadingStatus);
        }

        private void ObserveStability(bool settled, long tick)
        {
            if (!settled)
            {
                stable = settledSamples = 0;
                stableSince = 0;
                return;
            }
            if (stable >= StableFrames) return;
            if (settledSamples++ == 0) stableSince = tick;
            if (settledSamples >= StableFrames && tick - stableSince >= StablePoseTime) stable = StableFrames;
        }

        private void ScanEncounters(MiniFrame frame)
        {
            if (lastEncounterScan != 0 && frame.Tick - lastEncounterScan < EncounterInterval) return;
            lastEncounterScan = frame.Tick;
            CheckEncounters(frame);
        }

        private void UseFix(Similarity fit, bool animate = false)
        {
            tracking = fit;
            sceneChangePending = false;
            PointF point = fit.Apply(MiniFrame.Center);
            lastReliableFrame = lastSuccessfulCapture;
            lastLocations[currentMap.Id] = point;
            UpdateTrackedHeading(latest, fit, animate);
            atlas.Fix(point, fit.Scale, true, animate);
            CenterOpenedMap();
            if (animate) UpdateTrackingGuide(latest.Tick);
            else UpdateMapGuide();
        }

        private void UpdateTrackedHeading(MiniFrame frame, Similarity fit, bool animate)
        {
            double? heading = fit.MapHeading(frame.PlayerHeading);
            if (heading.HasValue)
            {
                lastHeadingTick = frame.Tick;
                atlas.SetPlayerHeading(heading, animate);
            }
            else if (!animate || lastHeadingTick == 0 || frame.Tick - lastHeadingTick > HeadingHoldTime)
                ClearTrackedHeading();
        }

        private void ClearTrackedHeading()
        {
            lastHeadingTick = 0;
            atlas.PlayerHeading = null;
        }

        private void UpdateTrackingGuide(long tick)
        {
            if (!IsMapSearch || (lastTrackingGuide != 0 && tick - lastTrackingGuide < TrackingGuideInterval)) return;
            lastTrackingGuide = tick;
            UpdateMapGuide();
        }

        private void LoseFix(string reason)
        {
            if (tracking.HasValue)
            {
                Cancel(ref search);
                nextSearch = 0;
            }
            trackingStatus = reason;
            tracking = null;
            locatedEncounterArea = null;
            missedMotion = false;
            automaticAnchor = null;
            atlas.SetAnchorMarker(anchor);
            ObserveStability(false, 0);
            ResetMinimapObservations();
            atlas.FinishPlayerMotion();
            atlas.Current = false;
            ClearTrackedHeading();
            lastTrackingGuide = 0;
            atlas.Invalidate();
            UpdateMapGuide();
            ShowState();
        }

        private void ResetFrames(string reason)
        {
            captures.Reset();
            Cancel(ref search);
            latest = null;
            lastSuccessfulCapture = 0;
            lastStatusUpdate = 0;
            recent.Clear();
            nextSearch = nextRegionSearch = 0;
            if (calibrationFrame != null || choosingIcon) CancelChoice();
            mini.SetFrame(null);
            LoseFix(reason);
        }

        private void RestartSearch(WikiPoint target)
        {
            CancelChoice();
            Cancel(ref search);
            regionEntry = null;
            anchor = target;
            if (target != null)
            {
                atlas.CenterAt(target.Location);
                actionStatus.Text = "用当前画面在锚点附近查找。请先在游戏中完成传送。";
            }
            else actionStatus.Text = "";
            atlas.Follow = true;
            nextSearch = 0;
            LoseFix(anchor == null ? "正在自动重定位" : "正在传送锚点附近重定位");
            TryAutomatic();
        }

        private PointF? RecentLocation(long tick)
        {
            PointF previous;
            return lastReliableFrame != 0 && tick >= lastReliableFrame && tick - lastReliableFrame <= NearbyLocationLifetime &&
                lastLocations.TryGetValue(currentMap.Id, out previous) ? previous : (PointF?)null;
        }

        private async Task<Tuple<MiniFrame, AbsoluteMatch>> FindWhileReacquiring(MiniFrame origin, GrayRaster reference,
            PointF? nearby, CancellationTokenSource request)
        {
            CancellationToken stop = request.Token;
            using (var wideSearch = CancellationTokenSource.CreateLinkedTokenSource(stop))
            {
                CancellationToken wideToken = wideSearch.Token;
                Task<AbsoluteMatch> wide = Task.Run(() => AbsoluteMatcher.Find(origin, reference, null, 0, wideToken), wideToken);
                try
                {
                    if (nearby.HasValue)
                    {
                        var local = await RetryNearbyWhileWideSearch(origin, reference, wide, request);
                        if (local != null) return local;
                    }
                    return Tuple.Create(origin, await wide);
                }
                finally
                {
                    CancelWideSearch(wide, wideSearch);
                }
            }
        }

        private static void CancelWideSearch(Task<AbsoluteMatch> wide, CancellationTokenSource source)
        {
            if (!wide.IsCompleted) source.Cancel();
            // 近处恢复无需等待全图退出，但仍观察后台任务的异常。
            wide.ContinueWith(failed => System.Diagnostics.Trace.TraceWarning("全图匹配失败。{0}", failed.Exception),
                TaskContinuationOptions.OnlyOnFaulted | TaskContinuationOptions.ExecuteSynchronously);
        }

        private async Task<Tuple<MiniFrame, AbsoluteMatch>> RetryNearbyWhileWideSearch(MiniFrame lastChecked,
            GrayRaster reference, Task<AbsoluteMatch> wide, CancellationTokenSource request)
        {
            CancellationToken stop = request.Token;
            while (!wide.IsCompleted && await Task.WhenAny(wide, Task.Delay(120, stop)) != wide)
            {
                stop.ThrowIfCancellationRequested();
                if (closing || search != request || tracking.HasValue || sceneChangePending ||
                    calibrationFrame != null || !SourceReady || !Fresh) break;
                MiniFrame frame = latest;
                PointF? recentLocation = RecentLocation(lastSuccessfulCapture);
                if (!recentLocation.HasValue) break;
                if (frame.ImageHash == lastChecked.ImageHash) continue;
                lastChecked = frame;
                AbsoluteMatch result = await Task.Run(() =>
                    AbsoluteMatcher.Find(frame, reference, recentLocation, 340, stop), stop);
                if (closing || search != request || !Fresh || tracking.HasValue || sceneChangePending ||
                    calibrationFrame != null || !SourceReady) break;
                if (result == null || result.Score < .86) continue;
                Similarity? aligned = Rebase(frame, result.Transform);
                if (aligned.HasValue && Calibration.InsideMap(aligned.Value.Apply(MiniFrame.Center), currentMap.Size))
                    return Tuple.Create(frame, result);
            }
            return null;
        }

        private async void TryAutomatic()
        {
            if (closing || AccountActionRunning || !SourceReady || !Fresh || calibrationFrame != null || search != null || AppClock.Now < nextSearch) return;
            if (tracking.HasValue && choosingIcon) return;
            if (raster.MissingTiles > 0)
            {
                if (!tracking.HasValue)
                {
                    trackingStatus = "概览底图缺片，可重读 Wiki 或手动校准";
                    ShowState();
                }
                nextSearch = AppClock.Now + 5000;
                return;
            }
            var request = new CancellationTokenSource();
            search = request;
            MiniFrame origin = latest;
            MapDefinition selectedMap = currentMap;
            GrayRaster reference = raster.Reference;
            RegionMatch entered = regionEntry;
            bool usedAnchor = anchor != null;
            bool afterSceneChange = sceneChangePending && !usedAnchor;
            PointF? seed = anchor != null ? anchor.Location : tracking.HasValue ? tracking.Value.Apply(MiniFrame.Center) : (PointF?)null;
            if (!seed.HasValue && entered != null) seed = entered.Fix.Transform.Apply(MiniFrame.Center);
            bool needsStrongNearbyMatch = false;
            if (!seed.HasValue && !afterSceneChange)
            {
                seed = RecentLocation(lastSuccessfulCapture);
                needsStrongNearbyMatch = seed.HasValue && lastSuccessfulCapture - lastReliableFrame > FrameLimit;
            }
            int radius = usedAnchor ? 340 : 180;
            bool acquiring = !tracking.HasValue;
            TeleportAnchor[] anchorCandidates = teleportAnchors;
            if (acquiring)
                trackingStatus = afterSceneChange ? "加载结束，正在匹配地区底图" : usedAnchor ? "正在锚点附近匹配画面" :
                    seed.HasValue ? "正在附近匹配小地图" : "正在匹配 Wiki 底图";
            ShowState();
            AbsoluteMatch result = null;
            RegionMatch regionMatch = null;
            TeleportAnchor confirmedAnchor = null;
            try
            {
                CancellationToken token = request.Token;
                if (!afterSceneChange)
                {
                    result = await Task.Run(() => AbsoluteMatcher.Find(origin, reference, seed, radius, token), token);
                    if (needsStrongNearbyMatch && result != null && result.Score < .86) result = null;
                }
                if (!closing && search == request && !tracking.HasValue && result == null && Fresh &&
                    (afterSceneChange || seed.HasValue || anchorCandidates.Length > 0 || AutoRegionAllowed) &&
                    AppClock.Now >= nextRegionSearch)
                {
                    nextRegionSearch = AppClock.Now + 2800;
                    trackingStatus = afterSceneChange ? "加载结束，正在匹配地区底图" : "正在扩大底图搜索范围";
                    ShowState();
                    if (!afterSceneChange && seed.HasValue)
                    {
                        PointF? nearby = !usedAnchor && entered == null ? RecentLocation(origin.Tick) : null;
                        var recovered = await FindWhileReacquiring(origin, reference, nearby, request);
                        origin = recovered.Item1;
                        result = recovered.Item2;
                    }
                    if (!closing && search == request && result == null && Fresh)
                    {
                        IEnumerable<MapDefinition> scope = AutoRegionAllowed ? maps.Items.OfType<MapDefinition>() : new[] { selectedMap };
                        MapDefinition[] regions = scope.ToArray();
                        RegionMatch[] found = await MatchRegions(regions.Where(map => afterSceneChange || map != selectedMap).ToArray(),
                            selectedMap, origin, reference, anchorCandidates, false, token);
                        regionMatch = UniqueRegionMatch(found);
                        if (!closing && search == request && Fresh && regionMatch == null)
                        {
                            trackingStatus = "底图暂未匹配，正在检查传送锚点";
                            ShowState();
                            found = await MatchRegions(regions.Where(map => AutoRegionAllowed || map == selectedMap).ToArray(),
                                selectedMap, origin, reference, anchorCandidates, true, token);
                            regionMatch = UniqueRegionMatch(found);
                        }
                    }
                }
                if (regionMatch != null && regionMatch.Map == selectedMap)
                {
                    result = regionMatch.Fix;
                    confirmedAnchor = regionMatch.Anchor;
                }
                else if (result != null && acquiring && !closing && search == request && !tracking.HasValue)
                {
                    AbsoluteMatch fix = result;
                    confirmedAnchor = await Task.Run(() => ConfirmAnchor(origin, reference, anchorCandidates, fix, token), token);
                }
            }
            catch (OperationCanceledException) { }
            catch (Exception error)
            {
                if (!closing && search == request) trackingStatus = "自动匹配无法完成。" + error.Message;
            }
            if (closing || search != request) return;
            search = null;
            nextSearch = AppClock.Now + (tracking.HasValue ? 7000 : 850);
            if (regionMatch != null && regionMatch.Map != selectedMap && AutoRegionAllowed && Fresh && SourceReady &&
                !tracking.HasValue && calibrationFrame == null)
            {
                Similarity? aligned = Rebase(origin, regionMatch.Fix.Transform);
                if (!aligned.HasValue || !Calibration.InsideMap(aligned.Value.Apply(MiniFrame.Center), regionMatch.Map.Size))
                {
                    trackingStatus = "上一帧已匹配，正在重找当前画面";
                    nextRegionSearch = 0;
                    ShowState();
                    return;
                }
                lastLocations[regionMatch.Map.Id] = aligned.Value.Apply(MiniFrame.Center);
                maps.SelectedItem = regionMatch.Map;
                regionEntry = new RegionMatch(regionMatch.Map, new AbsoluteMatch(aligned.Value, regionMatch.Fix.Score, regionMatch.Fix.Margin), regionMatch.Anchor);
                automaticAnchor = regionMatch.Anchor;
                if (automaticAnchor == null) atlas.SetAnchorMarker(null);
                else atlas.SetAnchorMarker(automaticAnchor.Point, automaticAnchor.Landing);
                trackingStatus = "已识别" + regionMatch.Map.Name + "，正在更新位置";
                ShowState();
                return;
            }
            if (result != null && Fresh && SourceReady && calibrationFrame == null)
            {
                Similarity? aligned = Rebase(origin, result.Transform);
                if (aligned.HasValue && Calibration.InsideMap(aligned.Value.Apply(MiniFrame.Center), currentMap.Size))
                {
                    if (tracking.HasValue) RebaseEncounterEvidence(tracking.Value, aligned.Value);
                    UseFix(aligned.Value);
                    trackingStatus = string.Format(CultureInfo.InvariantCulture, "自动定位  ·  图像匹配 {0:0%}", result.Score);
                    anchor = null;
                    if (acquiring)
                    {
                        automaticAnchor = confirmedAnchor ?? (entered == null ? null : entered.Anchor);
                        if (automaticAnchor == null) atlas.SetAnchorMarker(null);
                        else atlas.SetAnchorMarker(automaticAnchor.Point, automaticAnchor.Landing);
                    }
                    regionEntry = null;
                    nextSearch = AppClock.Now + 7000;
                    nextRegionSearch = 0;
                    ShowState();
                    return;
                }
                PointF earlier = result.Transform.Apply(MiniFrame.Center);
                if (!afterSceneChange && !tracking.HasValue && origin.Tick > lastReliableFrame && Calibration.InsideMap(earlier, currentMap.Size))
                {
                    lastReliableFrame = origin.Tick;
                    lastLocations[currentMap.Id] = earlier;
                    atlas.Fix(earlier, result.Transform.Scale, false);
                    trackingStatus = "上一帧已匹配，正在重找当前画面";
                    nextSearch = AppClock.Now;
                    ShowState();
                    return;
                }
            }
            if (!tracking.HasValue)
                trackingStatus = usedAnchor ? "锚点附近暂无可信匹配，可换锚点或手动校准" : "暂无可信自动匹配，可选锚点或手动校准";
            ShowState();
        }

        private static TeleportAnchor ConfirmAnchor(MiniFrame frame, GrayRaster raster, TeleportAnchor[] candidates, AbsoluteMatch match, CancellationToken token)
        {
            PointF position = match.Transform.Apply(MiniFrame.Center);
            double scale = match.Transform.Scale;
            TeleportAnchor candidate = TeleportAnchor.FindNear(candidates, position, scale);
            if (candidate == null) return null;
            AbsoluteMatch anchored = AbsoluteMatcher.Find(frame, raster, candidate.Landing, Math.Max(90, scale * 47), token);
            return anchored != null && Similarity.Distance(position, anchored.Transform.Apply(MiniFrame.Center)) <= scale * 9 &&
                TeleportAnchor.FindNear(candidates, anchored.Transform.Apply(MiniFrame.Center), anchored.Transform.Scale) == candidate ? candidate : null;
        }

        private static AbsoluteMatch FindAnchorFix(MiniFrame frame, GrayRaster raster, TeleportAnchor[] candidates, CancellationToken token)
        {
            AbsoluteMatch best = null;
            double runnerUp = 0;
            foreach (TeleportAnchor candidate in candidates.Where(point => point.Point != null))
            {
                token.ThrowIfCancellationRequested();
                AbsoluteMatch found = AbsoluteMatcher.Find(frame, raster, candidate.Landing, 90, token);
                if (found == null || found.Score < .84 ||
                    TeleportAnchor.FindNear(candidates, found.Transform.Apply(MiniFrame.Center), found.Transform.Scale) != candidate) continue;
                if (best == null || found.Score > best.Score)
                {
                    if (best != null) runnerUp = best.Score;
                    best = found;
                }
                else runnerUp = Math.Max(runnerUp, found.Score);
            }
            return best != null && best.Score - runnerUp >= .045 ? best : null;
        }

        private Task<RegionMatch[]> MatchRegions(MapDefinition[] regions, MapDefinition selected, MiniFrame frame,
            GrayRaster reference, TeleportAnchor[] candidates, bool anchorsOnly, CancellationToken token)
        {
            double minimumScore = regions.Length == 1 && regions[0] == selected ? .75 : .78;
            return Task.WhenAll(regions.Select(map => Task.Run(() => map == selected ?
                MatchRegion(map, frame, reference, candidates, anchorsOnly, minimumScore, token) :
                MatchRegion(map, frame, anchorsOnly, minimumScore, token), token)));
        }

        private static RegionMatch UniqueRegionMatch(RegionMatch[] found)
        {
            RegionMatch[] ranked = found.Where(match => match != null).OrderByDescending(match => match.Fix.Score).Take(2).ToArray();
            return ranked.Length > 0 && (ranked.Length == 1 || ranked[0].Fix.Score - ranked[1].Fix.Score >= .045) ? ranked[0] : null;
        }

        private RegionMatch MatchRegion(MapDefinition map, MiniFrame frame, bool anchorsOnly, double minimumScore, CancellationToken token)
        {
            try
            {
                using (MapRaster loaded = WikiClient.LoadRaster(map, token))
                    return loaded.MissingTiles == 0 ? MatchRegion(map, frame, loaded.Reference, null, anchorsOnly, minimumScore, token) : null;
            }
            catch (IOException error) { System.Diagnostics.Trace.TraceWarning(error.Message); return null; }
            catch (InvalidDataException error) { System.Diagnostics.Trace.TraceWarning(error.Message); return null; }
            catch (System.Net.WebException error) { System.Diagnostics.Trace.TraceWarning(error.Message); return null; }
        }

        private RegionMatch MatchRegion(MapDefinition map, MiniFrame frame, GrayRaster reference, TeleportAnchor[] candidates,
            bool anchorsOnly, double minimumScore, CancellationToken token)
        {
            AbsoluteMatch found = anchorsOnly ? null : AbsoluteMatcher.Find(frame, reference, null, 0, token);
            if (!anchorsOnly && (found == null || found.Score < minimumScore)) return null;
            candidates = candidates ?? teleportIndex.GetOrAdd(map.Id, _ => TeleportAnchor.Build(WikiClient.LoadPoints(map, token)));
            if (anchorsOnly) found = FindAnchorFix(frame, reference, candidates, token);
            return found == null ? null : new RegionMatch(map, found, ConfirmAnchor(frame, reference, candidates, found, token));
        }

        private Similarity? Rebase(MiniFrame origin, Similarity position)
        {
            int i = recent.FindIndex(link => link.Frame == origin);
            if (i < 0) return null;
            for (i++; i < recent.Count; i++)
            {
                Similarity? motion = recent[i].ToPrevious;
                if (!motion.HasValue) return null;
                position = position.After(motion.Value);
            }
            return position;
        }

        private void BeginCalibration()
        {
            if (!Fresh || !SourceReady) return;
            CancelChoice();
            Cancel(ref search);
            calibrationFrame = latest;
            mini.SetFrame(calibrationFrame);
            LoseFix("手动校准中");
            actionStatus.Text = "先点小地图中的固定地标，再点 Wiki 上相同位置。可添加两对或更多。";
            ShowPicks();
        }

        private void UseCalibration()
        {
            if (calibrationFrame == null || waitingLandmark.HasValue || !Fresh || !SourceReady) return;
            Similarity fit;
            string reason = Calibration.TryFit(landmarks, currentMap.Size, out fit);
            if (reason != null) { actionStatus.Text = reason; return; }
            Similarity? current = Rebase(calibrationFrame, fit);
            if (!current.HasValue)
            {
                Similarity? direct = FrameMatcher.Find(calibrationFrame, latest);
                if (direct.HasValue) current = fit.After(direct.Value);
            }
            if (!current.HasValue || !Calibration.InsideMap(current.Value.Apply(MiniFrame.Center), currentMap.Size))
            {
                actionStatus.Text = "当前画面已与校准画面失配，请退出校准后重新截取。";
                return;
            }
            CancelChoice();
            anchor = null;
            atlas.SetAnchorMarker(null);
            atlas.Follow = true;
            UseFix(current.Value);
            trackingStatus = "手动校准  ·  随画面跟踪";
            actionStatus.Text = "";
            nextSearch = AppClock.Now + 7000;
            ShowState();
        }

        private void CancelChoice()
        {
            if (calibrationFrame != null || choosingIcon) actionStatus.Text = "已取消选择。";
            calibrationFrame = null;
            waitingLandmark = null;
            landmarks.Clear();
            choosingIcon = false;
            mini.SetFrame(Fresh ? latest : null);
            ShowPicks();
        }

        private void ShowPicks()
        {
            mini.Choosing = calibrationFrame != null || choosingIcon;
            if (mini.Choosing) mapCompletionSelection = false;
            bool showMini = section == Section.Locate || (section == Section.Encounter && choosingIcon);
            if (miniPane.Visible != showMini)
            {
                miniPane.Visible = showMini;
                if (loaded)
                {
                    ShowLayout(dockedGameBounds);
                    if (section == Section.Encounter)
                        tools.ScrollControlIntoView(showMini ? (Control)miniPane : register);
                }
            }
            atlas.SelectingEncounter = choosingIcon || pickingAir;
            if (choosingIcon) previousChallengeChecks.Clear();
            mini.Marks = landmarks.Select(p => p.From).Concat(waitingLandmark.HasValue ? new[] { waitingLandmark.Value } : new PointF[0]).ToArray();
            mini.Invalidate();
            atlas.Choosing = calibrationFrame != null;
            UpdateMapVisibility();
            atlas.Pairs = landmarks.ToArray();
            atlas.Invalidate();
            EnableActions();
        }

        private void PickMini(PointF point)
        {
            if (choosingIcon) { AddEncounter(point); return; }
            if (calibrationFrame == null) return;
            if (!MiniFrame.Inside(point, 78)) { actionStatus.Text = "请选小地图内圈清晰可辨的固定地标。"; return; }
            if (landmarks.Count >= 6) { actionStatus.Text = "已标记 6 对地标，可以应用校准。"; return; }
            if (landmarks.Any(p => Similarity.Distance(p.From, point) < 23)) { actionStatus.Text = "这处地标与已选地标距离太近。"; return; }
            waitingLandmark = point;
            actionStatus.Text = "现在点击 Wiki 底图上的同一个地标。";
            ShowPicks();
        }

        private void PickMap(PointF at)
        {
            if (currentMap == null || !Calibration.InsideMap(at, currentMap.Size))
            {
                if (mapCompletionSelection || (chosen != null && chosen.IsReferencePoint)) ClearMapSelection();
                return;
            }
            if (calibrationFrame != null)
            {
                if (!waitingLandmark.HasValue) { actionStatus.Text = "先在小地图里选下一个地标。"; return; }
                if (landmarks.Any(p => Similarity.Distance(p.To, at) < 12)) { actionStatus.Text = "Wiki 上的地标距离太近。"; return; }
                landmarks.Add(new Landmark(waitingLandmark.Value, at));
                waitingLandmark = null;
                actionStatus.Text = landmarks.Count < 2 ? "已记录第一对，请再选一对相距较远的地标。" : "可以应用校准，或继续标记固定地标。";
                ShowPicks();
                return;
            }
            if (IsChipoSection)
            {
                WikiPoint spawn = atlas.PickGuideMarker(at);
                if (spawn != null)
                {
                    chosenSpawn = spawn;
                    UpdateMapGuide();
                    return;
                }
            }
            atlas.SelectedLocal = MapCompletionMode ? atlas.PickLocalEncounter(at) : null;
            chosen = atlas.SelectedLocal == null ? atlas.NearestPoint(at, encounterOnly: pickingAir) : null;
            atlas.Selected = chosen;
            mapCompletionSelection = MapCompletionMode && (atlas.SelectedLocal != null || (chosen != null && chosen.FeatureLabel != null));
            mapCompletionError = null;
            if (pickingAir)
            {
                MarkAerialPoint(chosen);
                return;
            }
            if (chosen != null && chosen.IsAnchor) anchors.SelectedItem = chosen;
            bool selected = chosen != null || atlas.SelectedLocal != null;
            string selectionText = chosen != null ? "已选 " + chosen + (chosen.IsAnchor ? "，可用作重定位锚点。" : "。") :
                atlas.SelectedLocal != null ? "已选 " + atlas.SelectedLocal.Label + "。" : "已清除点位选择。";
            actionStatus.Text = !selected && section == Section.Encounter && nearbyEncounters.Checked && !choosingIcon ? "" : selectionText;
            mapSelection.Text = selected ? selectionText : "";
            displayedImageMap = null;
            UpdateMapTarget();
            SyncEncounterHotkey();
            atlas.Invalidate();
        }

        private void ClearMapSelection()
        {
            mapCompletionSelection = false;
            chosen = atlas.Selected = null;
            atlas.SelectedLocal = null;
            if (actionStatus.Text == mapSelection.Text) actionStatus.Text = "";
            mapSelection.Text = "";
            UpdateMapTarget();
            SyncEncounterHotkey();
            atlas.Invalidate();
        }

        private void ToggleRegister()
        {
            if (pickingAir) SetAirMarking(false);
            if (choosingIcon) { CancelChoice(); return; }
            choosingIcon = true;
            actionStatus.Text = "点击游戏小地图上清晰可见的奇遇图标。可先在 Wiki 选择对应点位。";
            ShowPicks();
        }

        private void AddEncounter(PointF pixel)
        {
            if (!storeReady || !Fresh || !tracking.HasValue || stable < StableFrames || !SourceReady)
            {
                actionStatus.Text = "请等定位和画面稳定后再登记。";
                return;
            }
            Similarity fit = tracking.Value;
            PointF at = fit.Apply(pixel);
            byte[] template = IconTemplate.Register(latest, pixel);
            if (template == null || !Calibration.InsideMap(at, currentMap.Size))
            {
                actionStatus.Text = "请选择远离中心角色和外圈、边缘清晰的图标。";
                return;
            }
            WikiPoint visible = FindVisibleWikiPoint(latest, fit, pixel);
            double chosenDistance = chosen == null ? 0 : Similarity.Distance(chosen.Location, at);
            if (chosen != null && ((visible != null && visible != chosen) || chosenDistance > fit.Scale * 8 ||
                encounterPoints.Any(other => other != chosen && other.Feature == chosen.Feature &&
                !IsCompleted(other) && Similarity.Distance(other.Location, at) <= chosenDistance + fit.Scale * 2)))
            {
                actionStatus.Text = "无法确认图标属于所选 Wiki 点位。可点地图空白处后重新登记。";
                return;
            }
            WikiPoint target = chosen ?? visible;
            Encounter[] registered = progress.Records(currentMap.Id).ToArray();
            Encounter old = registered.FirstOrDefault(r => target != null ? (r.WikiPointKey ?? r.Key) == target.Id :
                r.Key.StartsWith("local-", StringComparison.Ordinal) && Similarity.Distance(r.Location, at) < fit.Scale * 9);
            if (old == null && target != null)
            {
                Encounter[] local = registered.Where(r => r.Stage == EncounterStage.Registered && r.WikiPointKey == null &&
                    r.Key.StartsWith("local-", StringComparison.Ordinal) && Similarity.Distance(r.Location, at) < fit.Scale * 4).Take(2).ToArray();
                if (local.Length == 1) old = local[0];
            }
            Encounter nearby = target == null ? registered.FirstOrDefault(r => r != old && r.Stage != EncounterStage.Complete &&
                !(r.WikiPointKey ?? r.Key).StartsWith("local-", StringComparison.Ordinal) && Similarity.Distance(r.Location, at) < fit.Scale * 9) : null;
            if (nearby != null)
            {
                actionStatus.Text = "附近已有此图标的登记，可在地图上选择该奇遇。";
                return;
            }
            if ((target != null && IsCompleted(target)) || (old != null && old.Stage != EncounterStage.Registered))
            {
                actionStatus.Text = "该点位已有完成或待核对记录。未完成时可在地图上选择它。";
                return;
            }
            string key = old != null ? old.Key : target != null ? target.Id : "local-" + Guid.NewGuid().ToString("N");
            string label = target == null ? string.Format("奇遇 ({0:0}, {1:0})", at.X, at.Y) : target.ToString();
            var record = new Encounter(currentMap.Id, key, label, at, fit.Angle, fit.Scale, template, EncounterStage.Registered,
                target != null && target.Id != key ? target.Id : null);
            if (!PutRecord(record)) return;
            choosingIcon = false;
            actionStatus.Text = "已登记。完成后可在地图上标记已完成。";
            ShowPicks();
        }

        private void CheckEncounters(MiniFrame frame)
        {
            if (!tracking.HasValue || calibrationFrame != null || !frame.Usable)
            {
                ResetMinimapObservations();
                return;
            }
            if (!storeReady || choosingIcon)
            {
                previousChallengeChecks.Clear();
                encounterSightings.Clear();
                return;
            }

            Similarity fit = tracking.Value;
            if (stable < StableFrames)
            {
                previousChallengeChecks.Clear();
                foreach (var watched in encounterSightings.ToArray())
                    if (!PauseEncounterSighting(watched.Value, fit.Unapply(watched.Value.Location), frame.Tick))
                        encounterSightings.Remove(watched.Key);
                return;
            }
            Encounter[] saved = progress.Records(currentMap.Id).ToArray();
            Dictionary<string, MinimapMark> seen = ReadMinimapMarks(frame, fit);
            CheckChallengeCompletion(frame, fit, saved, seen);

            foreach (Encounter record in saved)
            {
                if (record.Stage != EncounterStage.Registered || record.WikiPointKey != null ||
                    !record.Key.StartsWith("local-", StringComparison.Ordinal) || record.IsManualOnly ||
                    atlas.IsCompleted(record) || IsImported(record)) continue;

                PointF pixel = fit.Unapply(record.Location);
                Presence appearance = Math.Abs(fit.Scale / record.Scale - 1) > .075 ? Presence.Unknown :
                    IconTemplate.Observe(frame, pixel, record.Template, fit.Angle - record.Angle);
                WikiPoint linked = appearance == Presence.Present ? FindVisibleWikiPoint(frame, fit, pixel) : null;
                if (linked != null)
                {
                    encounterSightings.Remove(record.Key);
                    if (!progress.Records(currentMap.Id).Any(r => (r.WikiPointKey ?? r.Key) == linked.Id))
                        PutRecord(record.WithWikiPoint(linked.Id));
                    continue;
                }
                if (record.IgnoreChallengeCheck) continue;
                bool matched = appearance == Presence.Present &&
                    !encounterPoints.Any(point => Similarity.Distance(point.Location, record.Location) <= fit.Scale * 8);
                if (ObserveNearbyDisappearance(record.Key, record.Location, IconTemplate.OuterViewRadius, frame, fit,
                    matched ? record.Template : null, appearance != Presence.Absent) != null &&
                    SaveAutomaticEncounter(record, "已自动确认「" + record.Label + "」完成。")) encounterSightings.Remove(record.Key);
            }

            CheckNearbyEncounterCompletion(frame, fit, seen);
        }

        private Dictionary<string, MinimapMark> ReadMinimapMarks(MiniFrame frame, Similarity fit)
        {
            var seen = new Dictionary<string, MinimapMark>(StringComparer.Ordinal);
            var matched = new List<WikiPoint>();
            foreach (WikiPoint point in encounterPoints)
            {
                PointF expected = fit.Unapply(point.Location);
                int radius = point.Feature == WikiFeature.ExplorationChallenge ? MinimapGlyph.VisibleRadius : EncounterTrackingRadius(point.Feature);
                if (!MiniFrame.Inside(expected, radius)) continue;
                MinimapGlyph glyph = GetMinimapGlyph(point.Feature);
                if (glyph == null) continue;
                MinimapMark? hit = glyph.FindVisible(frame, expected);
                if (hit.HasValue)
                {
                    seen[point.Id] = hit.Value;
                    matched.Add(point);
                }
            }

            var disputed = new HashSet<string>(StringComparer.Ordinal);
            foreach (WikiPoint point in matched)
            {
                if (IsCompleted(point)) continue;
                PointF pixel = seen[point.Id].Center;
                double distance = Similarity.Distance(fit.Unapply(point.Location), pixel);
                if (matched.Any(other => other != point && other.Feature == point.Feature &&
                    Similarity.Distance(seen[other.Id].Center, pixel) <= 3 &&
                    Similarity.Distance(fit.Unapply(other.Location), pixel) <= distance + 1)) disputed.Add(point.Id);
            }

            var visible = new HashSet<string>(matched.Where(point => !IsCompleted(point) && !disputed.Contains(point.Id))
                .Select(point => point.Id), StringComparer.Ordinal);
            foreach (string key in seen.Keys.Where(key => !visible.Contains(key)).ToArray()) seen.Remove(key);
            return seen;
        }

        private void ResetMinimapObservations()
        {
            lastEncounterScan = 0;
            previousChallengeChecks.Clear();
            encounterSightings.Clear();
        }

        private void RebaseEncounterEvidence(Similarity previous, Similarity aligned)
        {
            double shift = Similarity.Distance(aligned.Unapply(previous.Apply(MiniFrame.Center)), MiniFrame.Center);
            double ratio = previous.Scale / aligned.Scale, turn = previous.Angle - aligned.Angle;
            double horizontal = ratio * Math.Cos(turn) - 1, vertical = ratio * Math.Sin(turn);
            if (shift + MinimapGlyph.VisibleRadius * Math.Sqrt(horizontal * horizontal + vertical * vertical) > 3) ResetMinimapObservations();
            if (shift > 6) ObserveStability(false, 0);
        }

        private bool IsCompleted(WikiPoint point)
        {
            return atlas.IsCompleted(point);
        }

        private MinimapGlyph GetMinimapGlyph(WikiFeature feature)
        {
            MinimapGlyph glyph;
            if (minimapGlyphs.TryGetValue(feature, out glyph)) return glyph;
            Bitmap image = atlas.FeatureIcon(feature);
            if (image == null) return null;
            minimapGlyphs.Add(feature, glyph = new MinimapGlyph(image, feature));
            return glyph;
        }

        private WikiPoint FindVisibleWikiPoint(MiniFrame frame, Similarity fit, PointF pixel)
        {
            PointF location = fit.Apply(pixel);
            WikiPoint[] matches = encounterPoints.Where(point => !IsCompleted(point) && Similarity.Distance(point.Location, location) <= fit.Scale * 8)
                .Where(point => { MinimapGlyph glyph = GetMinimapGlyph(point.Feature); return glyph != null && glyph.Find(frame, pixel, 4).HasValue; })
                .Take(2).ToArray();
            return matches.Length == 1 ? matches[0] : null;
        }

        private void CheckChallengeCompletion(MiniFrame frame, Similarity fit, Encounter[] saved, Dictionary<string, MinimapMark> seen)
        {
            var checks = new HashSet<string>(StringComparer.Ordinal);
            foreach (WikiPoint point in encounterPoints)
            {
                MinimapMark mark;
                if (point.Feature != WikiFeature.ExplorationChallenge || IsCompleted(point) || !seen.TryGetValue(point.Id, out mark) ||
                    Similarity.Distance(fit.Unapply(point.Location), mark.Center) > 6 || !ChallengeCompletion.HasCheck(frame, mark) ||
                    HasAmbiguousMarker(frame, fit, point, mark.Center, checkCompletedChallenges: true)) continue;
                if (saved.Any(item => item.IgnoreChallengeCheck && MatchesEncounterPoint(item, point))) continue;
                Encounter record = saved.FirstOrDefault(item => MatchesEncounterPoint(item, point));
                checks.Add(point.Id);
                if (!previousChallengeChecks.Contains(point.Id)) continue;

                if (record == null)
                {
                    byte[] template = IconTemplate.Register(frame, mark.Center);
                    if (template == null) continue;
                    record = new Encounter(currentMap.Id, point.Id, point.ToString(), fit.Apply(mark.Center), fit.Angle, fit.Scale, template, EncounterStage.Complete);
                }
                SaveAutomaticEncounter(record, "已识别完成勾并隐藏「" + record.Label + "」。");
            }
            previousChallengeChecks = checks;
        }

        private void CheckNearbyEncounterCompletion(MiniFrame frame, Similarity fit, Dictionary<string, MinimapMark> seen)
        {
            foreach (WikiPoint point in encounterPoints)
            {
                PointF expected = fit.Unapply(point.Location);
                int radius = EncounterTrackingRadius(point.Feature);
                if (!MiniFrame.Inside(expected, radius) || IsCompleted(point))
                {
                    encounterSightings.Remove(point.Id);
                    continue;
                }

                MinimapMark mark;
                bool matched = seen.TryGetValue(point.Id, out mark);
                byte[] template = null;
                if (matched && IconTemplate.InView(mark.Center) &&
                    Similarity.Distance(expected, mark.Center) <= 5 &&
                    !HasAmbiguousMarker(frame, fit, point, mark.Center, checkCompletedChallenges: true))
                    template = IconTemplate.Register(frame, mark.Center);
                EncounterSighting watch = ObserveNearbyDisappearance(point.Id, point.Location, radius, frame, fit, template, matched);
                if (watch == null) continue;

                Encounter[] records = progress.Records(currentMap.Id).ToArray();
                Encounter[] matching = records.Where(item => MatchesEncounterPoint(item, point)).ToArray();
                if (matching.Length <= 1 && !matching.Any(item => item.IgnoreChallengeCheck))
                {
                    Encounter record = matching.FirstOrDefault() ?? new Encounter(currentMap.Id, point.Id, point.ToString(),
                        point.Location, watch.Fit.Angle, watch.Fit.Scale, watch.Template, EncounterStage.Registered);
                    string[] savedKeys = RecoveryKeys(record, null);
                    bool keyOccupied = records.Any(item => item.Key == record.Key && !MatchesEncounterPoint(item, point));
                    bool sharedKey = points != null && points.Any(other => other.Id != point.Id &&
                        (savedKeys.Contains(other.Id) || other.Keys.Any(savedKeys.Contains)));
                    if (!keyOccupied && !sharedKey && !SaveAutomaticEncounter(record, "已自动确认「" + record.Label + "」完成。")) continue;
                }
                encounterSightings.Remove(point.Id);
            }
        }

        private static int EncounterTrackingRadius(WikiFeature feature)
        {
            return feature == WikiFeature.Astraxiom ? AstraxiomEncounterRadius : IconTemplate.OuterViewRadius;
        }

        private EncounterSighting ObserveNearbyDisappearance(string key, PointF location, int radius, MiniFrame frame, Similarity fit,
            byte[] template, bool obscured)
        {
            PointF expected = fit.Unapply(location);
            EncounterSighting watch;
            encounterSightings.TryGetValue(key, out watch);
            if (!MiniFrame.Inside(expected, radius))
            {
                encounterSightings.Remove(key);
                return null;
            }
            if (template != null && IconTemplate.InView(expected))
            {
                if (watch == null) encounterSightings[key] = watch = new EncounterSighting(location, radius);
                watch.Template = template;
                watch.Fit = fit;
                watch.Expected = expected;
                watch.PassedPlayer = false;
                watch.Loss.Observe(Presence.Present, frame.Tick);
                return null;
            }
            if (watch == null) return null;
            if (!IconTemplate.InView(expected))
            {
                PauseEncounterSighting(watch, expected, frame.Tick);
                return null;
            }
            if (watch.PassedPlayer)
            {
                watch.Expected = expected;
                watch.PassedPlayer = false;
            }
            if (Similarity.Distance(watch.Expected, expected) > 5 || Math.Abs(fit.Scale / watch.Fit.Scale - 1) > .075)
            {
                encounterSightings.Remove(key);
                return null;
            }
            Presence appearance = obscured ? Presence.Occluded :
                IconTemplate.Observe(frame, expected, watch.Template, fit.Angle - watch.Fit.Angle);
            if (appearance != Presence.Absent) appearance = Presence.Occluded;
            bool disappeared = watch.Loss.Observe(appearance, frame.Tick);
            if (!watch.Loss.Seen && appearance == Presence.Absent) encounterSightings.Remove(key);
            return disappeared ? watch : null;
        }

        private static bool PauseEncounterSighting(EncounterSighting watch, PointF expected, long tick)
        {
            if (!MiniFrame.Inside(expected, watch.Radius)) return false;
            watch.Loss.Observe(Presence.Occluded, tick);
            watch.PassedPlayer |= watch.Loss.Seen && MiniFrame.Inside(expected, IconTemplate.InnerViewRadius);
            return watch.Loss.Seen;
        }

        private bool HasAmbiguousMarker(MiniFrame frame, Similarity fit, WikiPoint point, PointF hit, bool checkCompletedChallenges = false)
        {
            if (points == null) return false;
            PointF where = fit.Apply(hit);
            double distance = Similarity.Distance(point.Location, where);
            return points.Any(other =>
            {
                if (other == point || other.Icon == WikiFeature.None) return false;
                double otherDistance = Similarity.Distance(other.Location, where);
                if (otherDistance > fit.Scale * 8) return false;
                if (!IsCompleted(other)) return CouldBeGlyph(frame, hit, point, other);
                return checkCompletedChallenges && other.Feature == point.Feature && otherDistance <= distance + fit.Scale;
            });
        }

        private bool CouldBeGlyph(MiniFrame frame, PointF pixel, WikiPoint point, WikiPoint other)
        {
            if (other.Icon == point.Feature || other.IsAnchor) return true;
            MinimapGlyph alternate = GetMinimapGlyph(other.Icon);
            return alternate != null && alternate.Find(frame, pixel, 3).HasValue;
        }

        private bool IsImported(Encounter record, WikiPoint knownPoint = null)
        {
            string pointKey = record.WikiPointKey ?? record.Key;
            if (progress.Imported(record.MapId, pointKey) || (!record.IsManualCompletion && progress.Imported(record.MapId, record.Key))) return true;
            WikiPoint wiki = knownPoint ?? (currentMap == null || currentMap.Id != record.MapId || points == null ?
                null : points.FirstOrDefault(p => MatchesEncounterPoint(record, p)));
            return wiki != null && wiki.Keys.Any(key => progress.Imported(record.MapId, key));
        }

        private static bool MatchesEncounterPoint(Encounter record, WikiPoint point)
        {
            string key = record.WikiPointKey ?? record.Key;
            return point.Id == key || point.Keys.Contains(key);
        }

        private static string[] RecoveryKeys(Encounter record, WikiPoint point)
        {
            var keys = new[] { record.Key, record.WikiPointKey };
            if (point != null) return keys.Concat(new[] { point.Id }).Concat(point.Keys)
                .Where(key => key != null).Distinct(StringComparer.Ordinal).ToArray();
            return keys.Where(key => key != null).Distinct(StringComparer.Ordinal).ToArray();
        }

        private bool RestoreSavedAutomaticEncounter(Encounter record, WikiPoint point)
        {
            if (!storeReady || currentMap == null || currentMap.Id != record.MapId) return false;
            string[] keys = RecoveryKeys(record, point);
            try
            {
                if (!progress.RestoreAutomaticCompletion(record, keys, point == null ? null : point.Id))
                {
                    progressStatus.Text = "这条记录已变更或已有其他完成记录。";
                    return false;
                }
            }
            catch (Exception error)
            {
                progressStatus.Text = "恢复失败。" + error.Message;
                return false;
            }
            previousChallengeChecks.ExceptWith(keys);
            foreach (string key in keys) encounterSightings.Remove(key);
            if (ReferenceEquals(lastAutomaticCompletion, record))
            {
                lastAutomaticCompletion = null;
                lastAutomaticReveal = null;
                undoAutomatic.Visible = false;
            }
            RefreshEncounterProgress();
            if (loaded && section == Section.Encounter) ShowLayout(dockedGameBounds);
            progressStatus.Text = "已恢复为未完成 · " + record.Label;
            return true;
        }

        private bool PutRecord(Encounter record)
        {
            try { progress.Put(record); }
            catch (Exception error) { progressStatus.Text = "本机进度写入失败。" + error.Message; return false; }
            RefreshEncounterProgress();
            return true;
        }

        private bool SaveAutomaticEncounter(Encounter record, string message)
        {
            Encounter completed = record.WithStage(EncounterStage.Complete);
            if (!PutRecord(completed)) return false;
            string[] keys = record.WikiPointKey == null ? new[] { record.Key } : new[] { record.Key, record.WikiPointKey };
            lastAutomaticReveal = keys.Concat(encounterPoints.Where(p => keys.Contains(p.Id) || p.Keys.Any(keys.Contains)).Select(p => p.Id))
                .Distinct(StringComparer.Ordinal).ToArray();
            bool first = lastAutomaticCompletion == null;
            lastAutomaticCompletion = completed;
            undoAutomatic.Visible = true;
            undoAutomatic.AccessibleDescription = "撤销自动识别 " + completed.Label;
            if (first && loaded && section == Section.Encounter) ShowLayout(dockedGameBounds);
            progressStatus.Text = message;
            return true;
        }

        private void CompleteMapEncounter()
        {
            if (!CanCompleteEncounterPoint) return;
            bool returnFocus = completeOnMap.Focused;
            if (CompleteEncounter(SelectedWikiEncounter(), SelectedLocalEncounter(), true) && returnFocus) atlas.Focus();
        }

        private bool CompleteEncounter(WikiPoint point, Encounter record, bool mapAction)
        {
            if (!storeReady || currentMap == null) return false;
            if (point != null)
            {
                record = atlas.Encounters.FirstOrDefault(item => item.Key == point.Id);
                if (record != null && record.WikiPointKey != null && record.WikiPointKey != point.Id)
                {
                    ShowManualCompletionError(mapAction, "点位关联有冲突", "该点的本机记录关联不一致，未修改进度。");
                    return false;
                }
                record = record ?? atlas.Encounters.FirstOrDefault(item => item.WikiPointKey == point.Id);
                if (record == null)
                    record = new Encounter(currentMap.Id, point.Id, point.ToString(), point.Location, 0, 1, null, EncounterStage.Complete);
            }
            if (record == null) return false;
            Encounter completed = record.CompleteManually();
            try { progress.Put(completed); }
            catch (Exception error)
            {
                ShowManualCompletionError(mapAction, "保存失败，可重试", "本机进度写入失败。" + error.Message);
                return false;
            }
            string pointKey = point == null ? record.Key : point.Id;
            lastManualCompletion = completed;
            lastManualWikiPoint = point ?? encounterPoints.FirstOrDefault(candidate => candidate.Id == (record.WikiPointKey ?? record.Key));
            previousChallengeChecks.Remove(pointKey);
            encounterSightings.Remove(pointKey);
            RefreshEncounterProgress();
            progressStatus.Text = "";
            return true;
        }

        private void ShowManualCompletionError(bool mapAction, string caption, string message)
        {
            if (mapAction)
            {
                mapCompletionError = caption;
                UpdateMapTarget();
            }
            progressStatus.Text = message;
        }

        private void UndoLastEncounterCompletion()
        {
            Encounter record = lastManualCompletion;
            if (record == null || !RestoreEncounterCompletion(record, new[] { record.WikiPointKey ?? record.Key })) return;
            bool wikiCompleted = IsImported(record, lastManualWikiPoint);
            string name = lastManualWikiPoint == null ? record.Label : lastManualWikiPoint.Name;
            lastManualCompletion = null;
            lastManualWikiPoint = null;
            RefreshEncounterProgress();
            progressStatus.Text = "已撤销手动标记 · " + name + (wikiCompleted ? "（Wiki 导入仍有效）" : "");
        }

        private void UndoLastAutomaticEncounter()
        {
            Encounter record = lastAutomaticCompletion;
            if (record == null || !RestoreEncounterCompletion(record, lastAutomaticReveal)) return;
            lastAutomaticCompletion = null;
            lastAutomaticReveal = null;
            undoAutomatic.Visible = false;
            RefreshEncounterProgress();
            if (loaded && section == Section.Encounter) ShowLayout(dockedGameBounds);
            progressStatus.Text = "已撤销自动识别 · " + record.Label;
        }

        private bool RestoreEncounterCompletion(Encounter record, string[] reveal)
        {
            if (!storeReady) return false;
            try
            {
                if (record.IsManualOnly)
                {
                    if (!progress.RemoveManualCompletion(record, reveal))
                        throw new InvalidOperationException("找不到这次手动标记。");
                }
                else progress.Put(record.UndoCompletion(), reveal);
            }
            catch (Exception error)
            {
                progressStatus.Text = "撤销失败。" + error.Message;
                return false;
            }
            if (currentMap != null && currentMap.Id == record.MapId)
            {
                previousChallengeChecks.ExceptWith(reveal);
                foreach (string key in reveal) encounterSightings.Remove(key);
            }
            return true;
        }

        private void Import()
        {
            if (!storeReady) return;
            using (var chooser = new OpenFileDialog { Filter = "Wiki 进度备份 (*.json)|*.json", Title = "选择公测 Wiki 进度备份" })
            {
                if (chooser.ShowDialog(this) != DialogResult.OK) return;
                try
                {
                    int count = progress.Import(chooser.FileName);
                    RefreshEncounterProgress();
                    progressStatus.Text = count == 0 ? "备份中的完成键已导入。" : "已合并 " + count + " 个 Wiki 完成键。";
                }
                catch (Exception error) { progressStatus.Text = "导入失败。" + error.Message; }
            }
        }

        private void RefreshEncounterProgress()
        {
            atlas.Encounters = currentMap == null ? new Encounter[0] : progress.Records(currentMap.Id).ToArray();
            atlas.Completed = currentMap == null ? new HashSet<string>(StringComparer.Ordinal) : progress.Completed(currentMap.Id, includeManual: false);
            atlas.ManuallyCompleted = new HashSet<string>(atlas.Encounters.Where(record => record.IsManualCompletion)
                .Select(record => record.WikiPointKey ?? record.Key), StringComparer.Ordinal);
            if (points != null)
                foreach (WikiPoint point in points)
                    if (point.Keys.Any(atlas.Completed.Contains)) atlas.Completed.Add(point.Id);
            if (chosen != null && IsCompleted(chosen))
            {
                chosen = atlas.Selected = null;
                if (actionStatus.Text == mapSelection.Text) actionStatus.Text = "";
                mapSelection.Text = "";
            }
            if (atlas.SelectedLocal != null && !atlas.Encounters.Contains(atlas.SelectedLocal))
            {
                atlas.SelectedLocal = null;
                if (actionStatus.Text == mapSelection.Text) actionStatus.Text = "";
                mapSelection.Text = "";
            }
            UpdateMapGuide();
            atlas.Invalidate();
        }

        private void ShowState()
        {
            if (catalogStatus.Length > 0) wikiStatus.Text = catalogStatus;
            else if (currentMap != null) wikiStatus.Text = rasterStatus + "  ·  " + pointsStatus;
            locationStatus.ForeColor = tracking.HasValue ? Theme.Teal : Theme.SoftInk;
            string text = captureEnabled ? trackingStatus : CaptureIdleStatus;
            if (atlas.Player.HasValue)
            {
                PointF p = atlas.Player.Value;
                text = string.Format("{0} ({1:0}, {2:0})  ·  {3}", tracking.HasValue ? "角色" : "上次可靠位置", p.X, p.Y, text);
            }
            if (automaticAnchor != null)
                text += "  ·  自动锚点 " + automaticAnchor.Point.Name;
            locationStatus.Text = text;
            UpdateStatusVisibility();
            EnableActions();
        }

        private void EnableActions()
        {
            bool ready = SourceReady && Fresh;
            automatic.Enabled = ready;
            startCalibration.Enabled = ready || calibrationFrame != null;
            startCalibration.Text = calibrationFrame == null ? "手动校准" : "取消校准";
            applyCalibration.Enabled = ready && calibrationFrame != null && landmarks.Count >= 2 && !waitingLandmark.HasValue;
            anchorReset.Enabled = ready && anchors.SelectedItem != null;
            register.Enabled = choosingIcon || (storeReady && ready && stable >= StableFrames && tracking.HasValue && calibrationFrame == null);
            register.Text = choosingIcon ? "取消登记" : "登记奇遇";
            importedButton.Enabled = storeReady;
            UpdateMapTarget();
        }

        private static void Cancel(ref CancellationTokenSource source)
        {
            if (source == null) return;
            source.Cancel();
            source = null;
        }

        protected override void OnFormClosed(FormClosedEventArgs e)
        {
            ReleaseResources();
            base.OnFormClosed(e);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) ReleaseResources();
            base.Dispose(disposing);
        }

        private void ReleaseResources()
        {
            if (closing) return;
            closing = true;
            ReleaseEncounterHotkey();
            StopWatchingEncounterHotkeyForeground();
            StopAccountAction();
            captures.Reset();
            pulse.Stop();
            pulse.Dispose();
            windowPulse.Stop();
            windowPulse.Dispose();
            liveRewardTimer.Dispose();
            Cancel(ref search);
            Cancel(ref mapLoad);
            Cancel(ref catalogLoad);
            Cancel(ref chipoLoad);
            if (game != null) game.Restore();
            if (raster != null) raster.Dispose();
            ReleaseChipoArtwork();
            SetEncounterImage(null);
        }
    }
}

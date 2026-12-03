using System;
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
    internal sealed partial class MainWindow
    {
        private static readonly WikiPoint[] NoGuidePoints = new WikiPoint[0];
        private const string FollowArea = "跟随所在子区", WholeMap = "本图全部";
        private readonly MapToolState mapTools;
        private readonly Label accountStatus = TextLabel("账号信息", 24), chipoStatus = TextLabel("", 22), chipoSummary = TextLabel("", 22);
        private readonly Label chipoStoryHint = TextLabel("", 22);
        private readonly Label starLevel = TextLabel("—", 50), homeLevel = TextLabel("—", 50);
        private readonly TableLayoutPanel accountLevels = new TableLayoutPanel(), accountCommands = new TableLayoutPanel();
        private readonly Button readInformation = Button("自动读取"), rescanCatalog = Button("重新扫描图鉴"),
            chipoRescan = Button("扫描图鉴"), chipoSupplement = Button("补扫漏项");
        private readonly CheckBox nearbyEncounters = ToolCheck("最近未完成", true), onlyAerial = ToolCheck("仅空中奇遇"),
            allChipos = ToolCheck("全部图鉴"), pendingChipos = ToolCheck("待补齐"),
            favoriteChiposOnly = ToolCheck("只看收藏");
        private readonly ComboBox encounterAreaPicker = Combo("奇遇子区");
        private readonly Label encounterAreaProgress = TextLabel("", 44);
        private ExplorationArea[] encounterAreas = MapPointSet.NoAreas;
        private ExplorationArea locatedEncounterArea, displayedEncounterArea;
        private bool changingEncounterAreas, waitingForEncounterArea;
        private readonly EncounterFilterTile encounterFixedChests = new EncounterFilterTile("宝箱", WikiFeature.FixedChest, false),
            encounterReading = new EncounterFilterTile("书籍", WikiFeature.Reading, false);
        private readonly EncounterFilterTile[] encounterKinds;
        private readonly Button markAir = Button("标注空中"), editCaught = Button("修正次数");
        private readonly Button favoriteChipo = Button("收藏奇波"), completeChipoSpawn = Button("完成当前点"),
            chipoOptions = Button("更多操作");
        private readonly ContextMenuStrip chipoOptionsMenu = new ContextMenuStrip();
        private readonly ToolStripMenuItem chipoHotkey = new ToolStripMenuItem("设置完成当前点快捷键"),
            undoChipoSpawn = new ToolStripMenuItem("撤销上次路线标记"), resetChipoRoute = new ToolStripMenuItem("开始新一轮路线"),
            refreshScanner = new ToolStripMenuItem("重读当前档案"), chooseScanner = new ToolStripMenuItem("应用历史档案…"),
            returnToCurrentChipo = new ToolStripMenuItem("返回当前账号进度");
        private readonly Panel chipoPane = new Panel();
        private readonly FlowLayoutPanel chipoTiles = new FlowLayoutPanel();
        private readonly TableLayoutPanel chipoToolbar = new TableLayoutPanel();
        private readonly Button previousChipos = Button("‹"), nextChipos = Button("›");
        private readonly Label chipoPageLabel = TextLabel("—", 30);
        private readonly ToolTip chipoDetails = new ToolTip();
        private readonly ComboBox chipoRegion = Combo("图鉴地区"), chipoAreaPicker = Combo("奇波子区");
        private readonly Button previousChipoArea = Button("‹"), nextChipoArea = Button("›");
        private ExplorationArea displayedChipoArea;
        private Dictionary<int, HashSet<string>> chipoAreaRoster = new Dictionary<int, HashSet<string>>();
        private readonly TextBox chipoQuery = new TextBox { Width = 106, MaxLength = 32, AccessibleName = "搜索奇波名称或编号" };
        private ChipoSpecies[] chipoCatalog;
        private ChipoSpecies[] chipoView = new ChipoSpecies[0];
        private int chipoPage, chiposPerPage = 6, chipoCardWidth = 144, chipoCardHeight = 150;
        private Bitmap chipoPortraits;
        private bool applyingChipoPageFilters;
        private readonly Dictionary<string, Rectangle> portraitCells = new Dictionary<string, Rectangle>(StringComparer.Ordinal);
        private ChipoSpecies chosenChipo;
        private WikiPoint[] chipoSpawns = NoGuidePoints;
        private WikiPoint[] remainingChipoSpawns;
        private WikiPoint chosenSpawn;
        private readonly Dictionary<Tuple<string, string>, List<string>> completedChipoRoutes =
            new Dictionary<Tuple<string, string>, List<string>>();
        private bool habitatOnly, centerChipo, browseSelectedChipo, mapToolsReady, pickingAir, scannerReading, syncingChipoRegion;
        private string chipoPreviewMap, scannerPath, scannerLoadedPath, scannerProblem, catalogError, encounterGuideText;
        private string favoriteChipoError, chipoCorrectionError;
        private Dictionary<string, ScannedChipo> scannerProgress = new Dictionary<string, ScannedChipo>(StringComparer.Ordinal);
        private CancellationTokenSource chipoLoad;

        private bool AutoRegionAllowed { get { return autoRegion.Checked && chipoPreviewMap == null; } }

        private static CheckBox ToolCheck(string text, bool enabled = false)
        {
            return new CheckBox { Text = text, Checked = enabled, AutoSize = true, ForeColor = Theme.Ink,
                Margin = new Padding(3, 6, 9, 5) };
        }

        private void BuildAccountRow()
        {
            accountStatus.Dock = DockStyle.Top;
            accountStatus.Font = Theme.StrongFont;
            accountStatus.ForeColor = Theme.Ink;
            foreach (TableLayoutPanel row in new[] { accountLevels, accountCommands })
            {
                row.Dock = DockStyle.Top;
                row.ColumnCount = 2;
                row.RowCount = 1;
                row.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
                row.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
                row.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            }
            accountLevels.Controls.Add(LevelCard("星识", starLevel), 0, 0);
            accountLevels.Controls.Add(LevelCard("家园", homeLevel), 1, 0);
            foreach (Button button in new[] { readInformation, rescanCatalog })
            {
                button.Dock = DockStyle.Fill;
                button.MinimumSize = Size.Empty;
                button.AutoSize = false;
                button.Margin = new Padding(0, 0, 5, 5);
            }
            readInformation.AccessibleDescription = "从游戏读取星识、家园等级和主线进度";
            rescanCatalog.AccessibleDescription = "打开星临图志并重新扫描当前账号";
            readInformation.Click += (s, e) => RunAccountAction(false);
            rescanCatalog.Click += (s, e) => RunAccountAction(true);
            accountCommands.Controls.Add(readInformation, 0, 0);
            accountCommands.Controls.Add(rescanCatalog, 1, 0);
            header.Controls.Add(accountCommands);
            header.Controls.Add(accountLevels);
            header.Controls.Add(accountStatus);
        }

        private static Panel LevelCard(string name, Label value)
        {
            var panel = new Panel { Dock = DockStyle.Fill, Margin = new Padding(0, 0, 5, 6), Padding = new Padding(9, 0, 9, 0) };
            panel.Paint += (s, e) => Theme.PaintCard(e.Graphics, panel.ClientRectangle, Theme.Cream, Theme.Brass);
            var caption = TextLabel(name, 0);
            caption.Dock = DockStyle.Fill;
            caption.BackColor = Color.Transparent;
            value.Dock = DockStyle.Right;
            value.Width = 67;
            value.BackColor = Color.Transparent;
            value.Font = Theme.ValueFont;
            value.ForeColor = Theme.Ink;
            value.TextAlign = ContentAlignment.MiddleRight;
            value.AccessibleName = name + "等级";
            panel.Controls.Add(caption);
            panel.Controls.Add(value);
            return panel;
        }

        private void BuildEncounterGuide()
        {
            encounterAreaPicker.Width = 146;
            encounterAreaPicker.Margin = new Padding(0, 0, 8, 5);
            encounterAreaProgress.AccessibleName = "本机奇遇进度";
            encounterAreaProgress.Font = Theme.StrongFont;
            encounterAreaProgress.ForeColor = Theme.Ink;
            var scopeLabel = TextLabel("子区", 27);
            scopeLabel.AutoSize = true;
            scopeLabel.Font = Theme.StrongFont;
            scopeLabel.Margin = new Padding(0, 7, 9, 0);
            var options = Row(scopeLabel, encounterAreaPicker, nearbyEncounters);
            options.Dock = DockStyle.Top;
            options.Name = "guideOptions";
            options.TabIndex = 0;
            var kinds = Row(encounterKinds);
            kinds.Dock = DockStyle.Top;
            kinds.Name = "encounterFilterTiles";
            kinds.TabIndex = 1;
            foreach (EncounterFilterTile kind in encounterKinds)
                kind.Artwork = () => atlas.FeatureIcon((WikiFeature)kind.Tag);
            encounterControls.Controls.Add(kinds);
            encounterControls.Controls.Add(options);
            encounterAreaPicker.SelectedIndexChanged += (s, e) => { if (!changingEncounterAreas) UpdateMapGuide(); };
            SetEncounterAreas(MapPointSet.NoAreas);
            nearbyEncounters.CheckedChanged += (s, e) =>
            {
                if (nearbyEncounters.Checked && !pickingAir && !choosingIcon) actionStatus.Text = "";
                UpdateMapGuide();
            };
            onlyAerial.CheckedChanged += (s, e) =>
            {
                ShowAerialMarkers();
                if (onlyAerial.Checked && !nearbyEncounters.Checked) nearbyEncounters.Checked = true;
                else UpdateMapGuide();
            };
            foreach (CheckBox kind in encounterKinds) kind.CheckedChanged += (s, e) => UpdateMapGuide();
            markAir.Click += (s, e) => SetAirMarking(!pickingAir);
        }

        private void BuildChipoPane()
        {
            chipoPane.Size = new Size(530, 170);
            chipoPane.Margin = Padding.Empty;
            chipoTiles.Dock = DockStyle.Fill;
            chipoTiles.WrapContents = false;
            chipoTiles.AccessibleName = "奇波列表";
            foreach (Label status in new[] { chipoStatus, chipoStoryHint })
            {
                status.Dock = DockStyle.Bottom;
                status.AutoEllipsis = true;
                status.TextChanged += (s, e) =>
                {
                    status.Visible = status.Text.Length != 0;
                    if (loaded && !closing) ShowLayout(dockedGameBounds);
                };
                status.Visible = false;
            }
            chipoRegion.Width = 128;
            chipoRegion.Margin = new Padding(0, 2, 7, 5);
            chipoQuery.Width = 160;
            chipoQuery.ForeColor = Theme.Ink;
            chipoQuery.BorderStyle = BorderStyle.FixedSingle;
            chipoQuery.Margin = new Padding(0, 4, 8, 5);
            var regionLabel = TextLabel("地区", 30);
            var searchLabel = TextLabel("搜索", 30);
            foreach (Label label in new[] { regionLabel, searchLabel })
            {
                label.AutoSize = true;
                label.Margin = new Padding(0, 7, 7, 0);
            }
            chipoAreaPicker.Width = 138;
            chipoAreaPicker.DropDownWidth = 158;
            chipoAreaPicker.Margin = new Padding(2, 2, 2, 0);
            previousChipoArea.AccessibleName = "上一个奇波子区";
            nextChipoArea.AccessibleName = "下一个奇波子区";
            previousChipoArea.Click += (s, e) => StepChipoArea(-1);
            nextChipoArea.Click += (s, e) => StepChipoArea(1);
            var areaControls = Row(previousChipoArea, chipoAreaPicker, nextChipoArea);
            areaControls.Name = "chipoAreaControls";
            areaControls.WrapContents = false;
            areaControls.Margin = new Padding(0, 0, 8, 4);
            var commands = Row(regionLabel, chipoRegion, areaControls, searchLabel, chipoQuery, pendingChipos, allChipos,
                favoriteChiposOnly, completeChipoSpawn, chipoRescan, chipoSupplement, editCaught, favoriteChipo, chipoOptions);
            commands.Dock = DockStyle.Fill;
            commands.Name = "chipoFilters";
            foreach (Button button in new[] { previousChipos, nextChipos, previousChipoArea, nextChipoArea })
            {
                button.MinimumSize = new Size(29, 30);
                button.Padding = new Padding(2, 0, 2, 0);
                button.Margin = Padding.Empty;
            }
            previousChipos.AccessibleName = "上一页奇波";
            nextChipos.AccessibleName = "下一页奇波";
            previousChipos.Click += (s, e) => { chipoPage--; RenderChipoPage(); };
            nextChipos.Click += (s, e) => { chipoPage++; RenderChipoPage(); };
            chipoPageLabel.Width = 49;
            chipoPageLabel.TextAlign = ContentAlignment.MiddleCenter;
            chipoPageLabel.Margin = Padding.Empty;
            chipoPageLabel.AccessibleName = "奇波图鉴页码";
            var pager = Row(previousChipos, chipoPageLabel, nextChipos);
            pager.Dock = DockStyle.Fill;
            pager.WrapContents = false;
            pager.Name = "chipoPager";
            chipoToolbar.Dock = DockStyle.Top;
            chipoToolbar.Height = 37;
            chipoToolbar.ColumnCount = 2;
            chipoToolbar.RowCount = 2;
            chipoToolbar.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            chipoToolbar.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 113));
            chipoToolbar.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            chipoToolbar.RowStyles.Add(new RowStyle(SizeType.Absolute, 0));
            chipoToolbar.Controls.Add(commands, 0, 0);
            chipoToolbar.Controls.Add(pager, 1, 0);
            chipoSummary.Font = Theme.StrongFont;
            chipoSummary.ForeColor = Theme.Ink;
            chipoPane.Controls.Add(chipoTiles);
            chipoPane.Controls.Add(chipoStoryHint);
            chipoPane.Controls.Add(chipoStatus);
            chipoPane.Controls.Add(chipoToolbar);
            chipoAreaPicker.SelectedIndexChanged += (s, e) =>
            {
                if (!changingEncounterAreas && IsChipoSection) UpdateMapGuide();
            };
            allChipos.CheckedChanged += (s, e) =>
            {
                if (applyingChipoPageFilters) return;
                EnableChipoAreaControls();
                if (IsChipoSection) UpdateMapGuide();
                RefreshChipoListAtCurrentPage(false);
            };
            pendingChipos.CheckedChanged += (s, e) =>
            {
                if (!applyingChipoPageFilters) RefreshChipoListAtCurrentPage(false);
            };
            favoriteChiposOnly.CheckedChanged += (s, e) =>
            {
                if (applyingChipoPageFilters) return;
                EnableChipoAreaControls();
                if (IsChipoSection)
                {
                    if (!ClearUnfavoritedChipoTarget()) UpdateMapGuide();
                }
                RefreshChipoListAtCurrentPage(false);
            };
            chipoRegion.SelectedIndexChanged += (s, e) =>
            {
                var region = chipoRegion.SelectedItem as MapDefinition;
                if (syncingChipoRegion || region == null || region == currentMap) return;
                chipoPage = 0;
                browseSelectedChipo = false;
                chipoPreviewMap = region.Id;
                centerChipo = chosenChipo != null;
                maps.SelectedItem = region;
            };
            chipoQuery.TextChanged += (s, e) =>
            {
                if (!applyingChipoPageFilters) RefreshChipoListAtCurrentPage(false);
            };
            foreach (Control input in new Control[] { chipoQuery, chipoRegion, chipoAreaPicker })
            {
                input.GotFocus += (s, e) => SyncEncounterHotkey();
                input.LostFocus += (s, e) => SyncEncounterHotkey();
            }
            refreshScanner.Click += (s, e) => ReadScannerProgress(chooseFile: false, silentIfMissing: false);
            chooseScanner.Click += (s, e) => ReadScannerProgress(chooseFile: true, silentIfMissing: false);
            returnToCurrentChipo.Click += (s, e) => ReturnToCurrentChipoProgress();
            editCaught.Click += (s, e) => EditChipoProgress();
            favoriteChipo.Click += (s, e) => ToggleFavoriteChipo();
            completeChipoSpawn.Click += (s, e) => CompleteCurrentChipoSpawn();
            completeChipoSpawn.AccessibleDescription = "完成本轮当前刷新点并指向下一点，星结奖励单独读取";
            chipoRescan.AccessibleDescription = rescanCatalog.AccessibleDescription;
            chipoRescan.Click += (s, e) => RunAccountAction(true);
            chipoSupplement.AccessibleDescription = "重新读取当前图鉴或最近一次已保存扫描中的漏项";
            chipoSupplement.Click += (s, e) => RunAccountAction(true, supplement: true);
            chipoDetails.SetToolTip(completeChipoSpawn, completeChipoSpawn.AccessibleDescription);
            editCaught.AccessibleDescription = "查看选中奇波的读数来源并修正已计次数";
            chipoDetails.SetToolTip(editCaught, editCaught.AccessibleDescription);
            chipoHotkey.AccessibleName = "设置完成当前点快捷键";
            chipoHotkey.Click += (s, e) => EditGuideHotkey();
            undoChipoSpawn.Click += (s, e) => UndoChipoSpawn();
            resetChipoRoute.Click += (s, e) => ResetChipoRoute();
            chipoOptionsMenu.Items.AddRange(new ToolStripItem[] { undoChipoSpawn, resetChipoRoute, chipoHotkey,
                new ToolStripSeparator(), chooseScanner, refreshScanner, returnToCurrentChipo });
            chipoOptions.AccessibleDescription = "路线设置与历史档案";
            chipoOptions.Click += (s, e) => chipoOptionsMenu.Show(chipoOptions, new Point(0, chipoOptions.Height));
            ShowChipoActions();
        }

        private void SizeMapTools(int usable, int paneHeight)
        {
            SizeEncounterPane(usable, paneHeight);
            chipoStoryHint.Height = chipoStatus.Height = Math.Max(22, Font.Height + 4);
            Control filters = chipoToolbar.Controls["chipoFilters"];
            Control pager = chipoToolbar.Controls["chipoPager"] ?? filters.Controls["chipoPager"];
            bool narrowChipoToolbar = usable < 355;
            bool inlinePager = usable >= 355 && usable < 660;
            filters.Font = pager.Font = inlinePager ? Theme.DetailFont : Font;
            Size pagerSize = pager.GetPreferredSize(Size.Empty);
            int pagerWidth = Math.Max(113, pagerSize.Width);
            chipoToolbar.SetColumnSpan(filters, inlinePager || narrowChipoToolbar ? 2 : 1);
            chipoToolbar.ColumnStyles[1].Width = inlinePager ? 0 : pagerWidth;
            if (inlinePager)
            {
                if (pager.Parent != filters)
                {
                    pager.Dock = DockStyle.None;
                    filters.Controls.Add(pager);
                    filters.Controls.SetChildIndex(pager, 3);
                }
            }
            else
            {
                if (pager.Parent != chipoToolbar)
                {
                    pager.Dock = DockStyle.Fill;
                    chipoToolbar.Controls.Add(pager);
                }
                chipoToolbar.SetCellPosition(pager, new TableLayoutPanelCellPosition(narrowChipoToolbar ? 0 : 1, narrowChipoToolbar ? 1 : 0));
                chipoToolbar.SetColumnSpan(pager, narrowChipoToolbar ? 2 : 1);
            }
            int pagerHeight = narrowChipoToolbar ? Math.Max(32, pagerSize.Height) : 0;
            chipoToolbar.RowStyles[1].Height = pagerHeight;
            int filterWidth = inlinePager || narrowChipoToolbar ? usable : usable - pagerWidth;
            bool compactFilters = inlinePager && usable < 455;
            chipoQuery.Width = Math.Max(82, Math.Min(compactFilters ? 96 : inlinePager ? 105 : 160, filterWidth - 55));
            chipoRegion.Width = Math.Max(82, Math.Min(compactFilters ? 97 : inlinePager ? 112 : 128, filterWidth - 15));
            chipoAreaPicker.Width = Math.Min(compactFilters ? 98 : inlinePager ? 110 : 138,
                filterWidth - previousChipoArea.Width - nextChipoArea.Width - 12);
            filters.Controls["chipoAreaControls"].Margin = new Padding(0, 0, compactFilters ? 3 : 8, inlinePager ? 0 : 4);
            chipoQuery.Margin = new Padding(0, 4, 8, inlinePager ? 2 : 5);
            chipoRegion.Margin = new Padding(0, 2, 7, inlinePager ? 2 : 5);
            foreach (CheckBox filter in new[] { pendingChipos, allChipos, favoriteChiposOnly })
                filter.Margin = new Padding(3, inlinePager ? 4 : 6, compactFilters ? 3 : 9, inlinePager ? 3 : 5);
            foreach (Button command in new[] { completeChipoSpawn, chipoRescan, chipoSupplement, editCaught, favoriteChipo, chipoOptions })
                command.Margin = new Padding(0, 0, 7, inlinePager ? 1 : 5);
            chipoToolbar.Height = Math.Max(36, RowHeight(filters, filterWidth)) + pagerHeight;
            int cardHeight = Math.Max(150, Theme.DetailFont.Height * 2 + 110);
            int statusHeight = (chipoStatus.Text.Length == 0 ? 0 : chipoStatus.Height) +
                (chipoStoryHint.Text.Length == 0 ? 0 : chipoStoryHint.Height);
            if (IsChipoSection)
                cardHeight = Math.Min(cardHeight, Math.Max(Math.Max(72, Theme.DetailFont.Height * 2 + 37),
                    paneHeight - chipoToolbar.Height - statusHeight));
            chipoPane.Size = new Size(usable, Math.Max(paneHeight, chipoToolbar.Height + cardHeight + statusHeight));
            var empty = chipoTiles.Controls.OfType<Label>().FirstOrDefault();
            if (empty != null) empty.MaximumSize = new Size(Math.Max(150, usable - 12), 0);
            if (IsChipoSection && chipoPane.Height == paneHeight && tools.AutoScrollPosition != Point.Empty)
                tools.AutoScrollPosition = Point.Empty;
            int tileWidth = Math.Max(150, Theme.DetailFont.Height * 9);
            int perPage = Math.Max(1, usable / tileWidth);
            int cardWidth = Math.Min(usable, tileWidth) - 6;
            if (cardHeight != chipoCardHeight || cardWidth != chipoCardWidth || perPage != chiposPerPage)
            {
                if (perPage != chiposPerPage)
                {
                    int first = chipoPage * chiposPerPage;
                    var focused = chipoTiles.Controls.OfType<ChipoCard>().FirstOrDefault(card => card.Focused);
                    int keep = Array.IndexOf(chipoView, focused == null ? chosenChipo : (ChipoSpecies)focused.Tag);
                    chipoPage = (keep >= first && keep < first + chiposPerPage ? keep : first) / perPage;
                }
                chipoCardHeight = cardHeight;
                chipoCardWidth = cardWidth;
                chiposPerPage = perPage;
                if (IsChipoSection) RenderChipoPage();
            }
            SizeInformationPane(usable, paneHeight);
        }

        private static int RowHeight(Control row, int width)
        {
            row.MaximumSize = new Size(width, 0);
            return row.GetPreferredSize(new Size(width, 0)).Height;
        }

        private void LoadMapTools()
        {
            LoadChipoPortraits();
            try
            {
                mapTools.Load();
                mapToolsReady = true;
                scannerPath = mapTools.ScannerPath;
                ShowLevels();
                ShowEncounterHotkey();
                LoadRecentCatalogSupplement();
            }
            catch (Exception error)
            {
                accountStatus.Text = "本机信息读取失败";
                progressStatus.Text = "图鉴与空中标记读取失败。" + error.Message;
            }
            markAir.Enabled = mapToolsReady;
            UpdateAccountButtons();
        }

        private void ShowLevels()
        {
            starLevel.Text = LevelText(mapTools.StarLevel, false);
            homeLevel.Text = LevelText(mapTools.HomeLevel, false);
        }

        private static string LevelText(int? level, bool unit = true)
        {
            return level.HasValue ? level.Value.ToString(CultureInfo.CurrentCulture) + (unit ? " 级" : "") : "—";
        }

        private void LoadChipoPortraits()
        {
            const int cell = 80, columns = 12;
            string folder = WikiClient.CacheFolder;
            string imagePath = Path.Combine(folder, "chipo-portraits.png");
            string idPath = Path.Combine(folder, "chipo-portraits.txt");
            if (chipoPortraits != null || !File.Exists(imagePath) || !File.Exists(idPath)) return;
            try
            {
                string[] ids = File.ReadAllLines(idPath);
                var unique = new HashSet<string>(StringComparer.Ordinal);
                if (ids.Length == 0 || ids.Length > 1024 || ids.Any(id => !ChipoSpecies.IsId(id) || !unique.Add(id)))
                    throw new InvalidDataException("奇波头像编号清单无效。");
                using (var image = new Bitmap(imagePath))
                {
                    if (image.Width != columns * cell || image.Height != (ids.Length + columns - 1) / columns * cell)
                        throw new InvalidDataException("奇波头像图集尺寸与清单不符。");
                    chipoPortraits = new Bitmap(image);
                }
                for (int i = 0; i < ids.Length; i++)
                    portraitCells.Add(ids[i], new Rectangle(i % columns * cell, i / columns * cell, cell, cell));
            }
            catch (Exception error)
            {
                if (!(error is IOException || error is InvalidDataException || error is UnauthorizedAccessException || error is ArgumentException ||
                    error is System.Runtime.InteropServices.ExternalException || error is OutOfMemoryException)) throw;
                System.Diagnostics.Trace.TraceWarning("奇波头像无法读取。{0}", error.Message);
            }
        }

        private void ReleaseChipoArtwork()
        {
            chipoDetails.Dispose();
            chipoOptionsMenu.Dispose();
            if (chipoPortraits != null) chipoPortraits.Dispose();
        }

        private void ApplyChipoPageFilters()
        {
            bool favorites = section == Section.FavoriteChipo;
            applyingChipoPageFilters = true;
            try
            {
                chipoQuery.Clear();
                allChipos.Checked = false;
                pendingChipos.Checked = !favorites;
                favoriteChiposOnly.Checked = favorites;
                allChipos.Visible = !favorites;
                chipoAreaPicker.Parent.Visible = !favorites;
            }
            finally { applyingChipoPageFilters = false; }
            EnableChipoAreaControls();
            if (chosenChipo != null && !VisibleChipos().Contains(chosenChipo))
            {
                chosenChipo = null;
                browseSelectedChipo = false;
                centerChipo = false;
                UpdateChipoSpawns();
            }
            else UpdateMapGuide();
            RefreshChipoListAtCurrentPage(false);
            if (loaded) ShowLayout(dockedGameBounds);
        }

        private async void OpenChipoCatalog()
        {
            if (chipoLoad != null) return;
            if (chipoCatalog == null)
            {
                catalogError = null;
                chipoStatus.Text = "正在读取公测图鉴…";
                chipoLoad = new CancellationTokenSource();
                CancellationToken token = chipoLoad.Token;
                try
                {
                    var data = await Task.Run(() =>
                    {
                        ChipoSpecies[] catalog = WikiClient.LoadChipoCatalog(token);
                        return Tuple.Create(catalog, WikiClient.LoadChipoAreaRoster(catalog, token));
                    }, token);
                    chipoCatalog = data.Item1;
                    chipoAreaRoster = data.Item2;
                }
                catch (OperationCanceledException) { return; }
                catch (Exception error) { catalogError = "图鉴读取失败。" + error.Message; }
                finally { chipoLoad = null; }
            }
            if (closing) return;
            RefreshChipoList();
            if (chipoCatalog != null) ReadScannerProgress(chooseFile: false, silentIfMissing: true);
        }

        private async void ReadScannerProgress(bool chooseFile, bool silentIfMissing)
        {
            if (scannerReading || AccountActionRunning || chipoCatalog == null || closing) return;
            if (!RuntimeSetup.HasScanStorage())
            {
                scannerProblem = RuntimeSetup.ScanStorageUnavailable;
                RefreshChipoList();
                return;
            }
            string path = scannerPath;
            if (chooseFile)
            {
                string suggestedPath = path;
                try { if (suggestedPath == null) suggestedPath = ScannerProgress.FindDefault(); }
                catch (IOException error) { scannerProblem = "查找扫描记录失败。" + error.Message; }
                using (var chooser = new OpenFileDialog { Title = "选择历史图鉴档案", Filter = "扫描记录 (*.sqlite3)|*.sqlite3",
                    FileName = suggestedPath ?? ScannerProgress.DatabaseName })
                {
                    if (suggestedPath == null && Directory.Exists(mapTools.ScannerArchiveFolder)) chooser.InitialDirectory = mapTools.ScannerArchiveFolder;
                    if (chooser.ShowDialog(this) != DialogResult.OK) return;
                    path = chooser.FileName;
                }
            }
            if (path == null)
            {
                if (!silentIfMissing) { scannerProblem = "当前没有可刷新的历史图鉴档案。"; RefreshChipoList(); }
                return;
            }
            scannerReading = true;
            UpdateAccountButtons();
            string previousProblem = scannerProblem;
            scannerProblem = null;
            RefreshChipoList();
            try
            {
                Dictionary<string, ScannedChipo> result = await Task.Run(() => ScannerProgress.Read(path, chipoCatalog));
                if (closing) return;
                if (result.Count == 0) throw new InvalidDataException("扫描档案没有可用的图鉴条目。");
                if (chooseFile)
                {
                    if (MessageBox.Show(this, "将切换到该档案的独立图鉴视图。下次重新扫描图鉴后可返回游戏读数。",
                        "应用历史图鉴档案", MessageBoxButtons.OKCancel, MessageBoxIcon.Information) != DialogResult.OK)
                    {
                        scannerProblem = previousProblem;
                        return;
                    }
                    if (mapToolsReady) mapTools.SetScannerPath(path);
                    InvalidateLiveRewards();
                }
                scannerProgress = result;
                scannerPath = path;
                scannerLoadedPath = path;
            }
            catch (Exception error)
            {
                scannerProblem = (scannerProgress.Count == 0 ? "读取扫描记录失败。" : "刷新失败，暂时显示上次记录。") + error.GetBaseException().Message;
            }
            finally
            {
                scannerReading = false;
                if (!closing)
                {
                    UpdateAccountButtons();
                    RefreshChipoList();
                }
            }
        }

        private IEnumerable<ChipoSpecies> VisibleChipos()
        {
            if (chipoCatalog == null) return Enumerable.Empty<ChipoSpecies>();
            string map = currentMap == null ? null : currentMap.Id;
            ExplorationArea area = ActiveChipoArea;
            HashSet<string> areaSpecies = area == null ? null : ChipoSpeciesInArea(area);
            string query = chipoQuery.Text.Trim();
            string number = ScannerProgress.NormalizeNumber("NO." + query) ?? ScannerProgress.NormalizeNumber(query);
            return chipoCatalog.Where(entry => (areaSpecies != null ? areaSpecies.Contains(entry.Id) :
                    allChipos.Checked || favoriteChiposOnly.Checked || entry.InRegion(map)) &&
                (!favoriteChiposOnly.Checked || mapTools.IsFavoriteChipo(entry.Id)) &&
                (!pendingChipos.Checked || NeedsStarbonds(entry)) &&
                (query.Length == 0 || entry.Name.IndexOf(query, StringComparison.CurrentCultureIgnoreCase) >= 0 ||
                    entry.Number.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0 || entry.Number == number))
                .OrderByDescending(entry => entry.InRegion(map));
        }

        private ExplorationArea ActiveChipoArea
        {
            get
            {
                if (allChipos.Checked || favoriteChiposOnly.Checked) return null;
                object selected = chipoAreaPicker.SelectedItem;
                return Equals(selected, FollowArea) ? locatedEncounterArea : selected as ExplorationArea;
            }
        }

        private HashSet<string> ChipoSpeciesInArea(ExplorationArea area)
        {
            HashSet<string> listed;
            if (chipoAreaRoster.TryGetValue(area.Id, out listed)) return listed;
            return new HashSet<string>((points ?? NoGuidePoints).Where(point => point.ChipoIds.Length != 0 &&
                IsInChipoArea(point, area)).SelectMany(point => point.ChipoIds), StringComparer.Ordinal);
        }

        private bool IsInChipoArea(WikiPoint point, ExplorationArea area)
        {
            return area == null || ExplorationArea.AtPosition(encounterAreas, point.Location, null) == area;
        }

        private void EnableChipoAreaControls()
        {
            chipoAreaPicker.Enabled = encounterAreas.Length != 0 && !allChipos.Checked && !favoriteChiposOnly.Checked;
            previousChipoArea.Enabled = nextChipoArea.Enabled = chipoAreaPicker.Enabled;
        }

        private void StepChipoArea(int direction)
        {
            int count = encounterAreas.Length;
            if (count == 0 || allChipos.Checked || favoriteChiposOnly.Checked) return;
            int index = Array.IndexOf(encounterAreas, ActiveChipoArea);
            int next = index < 0 ? (direction > 0 ? 0 : count - 1) : (index + direction + count) % count;
            chipoAreaPicker.SelectedItem = encounterAreas[next];
        }

        private sealed class ChipoProgressView
        {
            internal const string Historical = "历史档案", AccountPending = "账号待核对", ManualUnverified = "本机手动 · 账号待核对",
                StandaloneScan = "本轮图鉴 · 账号待核对", SessionReward = "本会话到账 · 账号待核对";
            internal readonly ScannedChipo Record;
            internal readonly string Source;

            internal ChipoProgressView(ScannedChipo record, string source)
            {
                Record = record;
                Source = source;
            }

            internal string Badge
            {
                get
                {
                    string state;
                    switch (Record == null ? null : Record.Status)
                    {
                        case "remaining": state = "剩 " + Record.Remaining.Value + " 次"; break;
                        case "completed": state = "已领完"; break;
                        case "undiscovered": state = Record.Description.Contains("无星结奖励") ? "未发现 · 无星结奖励" : "未发现"; break;
                        case "no_reward": state = "无星结奖励"; break;
                        default: state = "进度未知"; break;
                    }
                    if (Source == Historical) return state + "\n" + Historical;
                    if (Source == AccountPending || Source == ManualUnverified || Source == StandaloneScan || Source == SessionReward)
                        return state + "\n" + AccountPending;
                    return state;
                }
            }
        }

        private bool NeedsStarbonds(ChipoSpecies species)
        {
            return NeedsStarbonds(species, EffectiveChipoProgress(species));
        }

        private static bool NeedsStarbonds(ChipoSpecies species, ChipoProgressView progress)
        {
            return species.RewardGoal > 0 && progress.Record != null &&
                (progress.Record.Status == "undiscovered" || progress.Record.Status == "remaining");
        }

        private ChipoProgressView EffectiveChipoProgress(ChipoSpecies species)
        {
            ScannedChipo live = DisplayLiveReward(species);
            if (live != null) return new ChipoProgressView(live, IsCurrentChipoAccountVerified ? "实时到账" : ChipoProgressView.SessionReward);
            ScannedChipo manual = ChipoManualRecord(species, DisplayManualChipoCount(species));
            if (manual != null) return new ChipoProgressView(manual, IsCurrentChipoAccountVerified ? "手动修正" : ChipoProgressView.ManualUnverified);
            ScannedChipo pending = DisplayPendingSessionChipoReward(species);
            if (pending != null && IsStandaloneCatalogRun) return new ChipoProgressView(pending, ChipoProgressView.SessionReward);
            ScannedChipo scanned = DisplayCatalogChipoScan(species);
            if (scanned != null) return new ChipoProgressView(scanned, ChipoScanSource());
            if (pending != null) return new ChipoProgressView(pending, ChipoProgressView.SessionReward);
            if (species.RewardGoal == 0) return new ChipoProgressView(ScannerProgress.Create(species, "no_reward", null), null);
            bool accountPending = HasUnverifiedChipoScan(species) || mapTools.HasUnverifiedLiveReward(species.Id);
            return new ChipoProgressView(null, accountPending ? ChipoProgressView.AccountPending : null);
        }

        private string ChipoScanSource()
        {
            return IsHistoricalScannerProgress ? ChipoProgressView.Historical : IsStandaloneCatalogRun ? ChipoProgressView.StandaloneScan : "图鉴扫描";
        }

        private static ScannedChipo ChipoManualRecord(ChipoSpecies species, int? count)
        {
            if (!count.HasValue || species.RewardGoal <= 0 || count.Value < 0 || count.Value > species.RewardGoal) return null;
            int remaining = species.RewardGoal - count.Value;
            return ScannerProgress.Create(species, remaining == 0 ? "completed" : "remaining", remaining);
        }

        private string ChipoProgressDetails(ChipoSpecies species, ChipoProgressView progress)
        {
            var details = new List<string> { progress.Source == null ? progress.Badge : progress.Source + " · " +
                (progress.Record == null ? "进度未知" : progress.Record.Description) };
            ScannedChipo scan = DisplayCatalogChipoScan(species);
            string scanSource = ChipoScanSource();
            if (scan != null && progress.Source != scanSource) details.Add(scanSource + " · " + scan.Description);
            if (scan == null && HasUnverifiedChipoScan(species)) details.Add("图鉴扫描 · 账号待核对");
            ScannedChipo pending = DisplayPendingSessionChipoReward(species);
            if (pending != null && progress.Source != ChipoProgressView.SessionReward)
                details.Add("本会话到账 · 剩 " + pending.Remaining.Value + " 次 · 账号待核对");
            if (progress.Source == "实时到账" && IsCurrentChipoAccountVerified)
            {
                ScannedChipo manual = ChipoManualRecord(species, DisplayManualChipoCount(species));
                if (manual != null) details.Add("手动修正 · " + manual.Description);
            }
            ScannedChipo unverified = ChipoManualRecord(species, UnverifiedManualChipoCount(species));
            if (unverified != null && progress.Source != ChipoProgressView.ManualUnverified)
                details.Add(ChipoProgressView.ManualUnverified + " · " + unverified.Description);
            return string.Join(Environment.NewLine, details);
        }

        private void RefreshChipoList()
        {
            RefreshChipoListAtCurrentPage(true);
        }

        private void RefreshChipoListAtCurrentPage(bool keepCurrentPage)
        {
            if (section == Section.Information) { ShowInformation(); return; }
            if (!IsChipoSection) return;
            SyncChipoRegions();
            ChipoSpecies anchor = null;
            if (keepCurrentPage)
            {
                var cards = chipoTiles.Controls.OfType<ChipoCard>();
                var anchorCard = cards.FirstOrDefault(card => card.Focused) ?? cards.FirstOrDefault(card => card.Tag == chosenChipo);
                anchor = anchorCard == null ? chipoView.Skip(chipoPage * chiposPerPage).FirstOrDefault() : (ChipoSpecies)anchorCard.Tag;
            }
            chipoView = VisibleChipos().ToArray();
            int index = Array.IndexOf(chipoView, anchor);
            if (!keepCurrentPage) chipoPage = 0;
            else if (index >= 0) chipoPage = index / chiposPerPage;
            RenderChipoPage();
            ShowChipoStatus();
        }

        private void RenderChipoPage()
        {
            int pages = (chipoView.Length + chiposPerPage - 1) / chiposPerPage;
            chipoPage = Math.Max(0, Math.Min(chipoPage, pages - 1));
            previousChipos.Enabled = chipoPage > 0;
            nextChipos.Enabled = chipoPage + 1 < pages;
            chipoPageLabel.Text = pages == 0 ? "—" : (chipoPage + 1) + "/" + pages;
            var previousFocus = chipoTiles.Controls.OfType<ChipoCard>().FirstOrDefault(card => card.Focused);
            ChipoSpecies focusedSpecies = previousFocus == null ? null : (ChipoSpecies)previousFocus.Tag;
            ChipoCard restoredFocus = null;
            chipoTiles.SuspendLayout();
            try
            {
                chipoTiles.FlowDirection = pages == 0 ? FlowDirection.TopDown : FlowDirection.LeftToRight;
                foreach (Control old in chipoTiles.Controls.Cast<Control>().ToArray())
                {
                    chipoDetails.SetToolTip(old, null);
                    old.Dispose();
                }
                foreach (ChipoSpecies item in chipoView.Skip(chipoPage * chiposPerPage).Take(chiposPerPage))
                {
                    Rectangle portrait;
                    portraitCells.TryGetValue(item.Id, out portrait);
                    ChipoProgressView progress = EffectiveChipoProgress(item);
                    bool completed = progress.Record != null && progress.Record.Status == "completed";
                    Color badge = completed ? Color.FromArgb(228, 241, 228) : NeedsStarbonds(item, progress) ? Theme.PaleTeal : Theme.DisabledFill;
                    Color ink = completed ? Color.FromArgb(42, 88, 63) : Theme.Teal;
                    string details = ChipoProgressDetails(item, progress);
                    var entry = new ChipoCard(item, progress.Badge, badge, ink, chipoPortraits, portrait, mapTools.IsFavoriteChipo(item.Id));
                    entry.ProgressDetails = details;
                    entry.Size = new Size(chipoCardWidth, chipoCardHeight);
                    HighlightChipo(entry);
                    entry.Click += (s, e) => SelectChipo(item);
                    chipoTiles.Controls.Add(entry);
                    chipoDetails.SetToolTip(entry, item.Label + Environment.NewLine + details);
                    if (item == focusedSpecies) restoredFocus = entry;
                }
                if (pages == 0 && chipoCatalog != null)
                {
                    ShowEmptyChipoPage();
                }
            }
            finally { chipoTiles.ResumeLayout(true); }
            UpdateChipoProgressActions();
            if (focusedSpecies != null)
            {
                if (restoredFocus != null) restoredFocus.Focus();
                else chipoQuery.Focus();
            }
        }

        private void ShowEmptyChipoPage()
        {
            bool searching = chipoQuery.Text.Trim().Length != 0;
            string message, action = null;
            Control input = null;
            if (favoriteChiposOnly.Checked && !chipoCatalog.Any(item => mapTools.IsFavoriteChipo(item.Id)))
            {
                message = "还没有收藏。可在图鉴选中卡片后点「收藏奇波」。";
                if (section == Section.FavoriteChipo) action = "浏览全部图鉴";
                else
                {
                    action = "关闭只看收藏";
                    input = favoriteChiposOnly;
                }
            }
            else if (searching)
            {
                message = favoriteChiposOnly.Checked ? "当前筛选的收藏中没有匹配的名称或编号。" : "当前范围和筛选中没有匹配的名称或编号。";
                action = "清除搜索";
                input = chipoQuery;
            }
            else if (pendingChipos.Checked)
            {
                message = favoriteChiposOnly.Checked ? "收藏中暂无已确认待补齐的奇波。" : "当前范围暂无已确认待补齐的奇波。";
                action = "关闭待补齐";
                input = pendingChipos;
            }
            else message = "当前范围暂无奇波，可切换子区或查看全部图鉴。";
            var empty = TextLabel(message, 33);
            empty.AutoSize = true;
            empty.MaximumSize = new Size(Math.Max(150, chipoPane.Width - 12), 0);
            empty.Margin = new Padding(1, 7, 0, 3);
            chipoTiles.Controls.Add(empty);
            if (action == null) return;
            var reset = Button(action);
            reset.Click += (s, e) =>
            {
                if (input == null)
                {
                    OpenMapSearch(Section.Chipo);
                    pendingChipos.Checked = false;
                    allChipos.Checked = true;
                    sectionButtons[3].Focus();
                    return;
                }
                if (input == chipoQuery) chipoQuery.Clear();
                else ((CheckBox)input).Checked = false;
                input.Focus();
            };
            chipoTiles.Controls.Add(reset);
        }

        private void SyncChipoRegions()
        {
            syncingChipoRegion = true;
            try
            {
                if (!chipoRegion.Items.Cast<object>().SequenceEqual(maps.Items.Cast<object>()))
                {
                    chipoRegion.Items.Clear();
                    chipoRegion.Items.AddRange(maps.Items.Cast<object>().ToArray());
                }
                chipoRegion.SelectedItem = currentMap;
            }
            finally { syncingChipoRegion = false; }
        }

        private void HighlightChipo(ChipoCard tile)
        {
            tile.Selected = tile.Tag == chosenChipo;
            tile.AccessibleDescription = (tile.Selected ? "当前地图目标" : "在地图显示刷新点") + "。" + tile.ProgressDetails;
            tile.Invalidate();
        }

        private void SelectChipo(ChipoSpecies species)
        {
            chosenChipo = species;
            favoriteChipoError = chipoCorrectionError = null;
            chosenSpawn = null;
            centerChipo = true;
            browseSelectedChipo = true;
            foreach (ChipoCard tile in chipoTiles.Controls.OfType<ChipoCard>()) HighlightChipo(tile);
            UpdateChipoProgressActions();
            StartLiveCapture();
            if (!BrowseSelectedChipoRegion()) UpdateChipoSpawns();
        }

        private bool BrowseSelectedChipoRegion()
        {
            if (!browseSelectedChipo || !IsChipoSection || currentMap == null) return false;
            browseSelectedChipo = false;
            bool exactHere = points == null ? chosenChipo.SpawnRegions.Contains(currentMap.Id) :
                points.Any(point => point.ChipoIds.Contains(chosenChipo.Id));
            bool preferSpawnRegion = favoriteChiposOnly.Checked && chosenChipo.SpawnRegions.Length != 0;
            if (exactHere || (!preferSpawnRegion && chosenChipo.Habitats[currentMap.Id].Any()) ||
                (!allChipos.Checked && !favoriteChiposOnly.Checked && chosenChipo.Regions.Contains(currentMap.Id))) return false;
            string[] targetRegions = chosenChipo.SpawnRegions.Length > 0 ? chosenChipo.SpawnRegions : chosenChipo.Regions;
            MapDefinition region = maps.Items.OfType<MapDefinition>().FirstOrDefault(map => targetRegions.Contains(map.Id));
            if (region == null || region == currentMap) return false;
            chipoPreviewMap = region.Id;
            maps.SelectedItem = region;
            return true;
        }

        private void UpdateChipoSpawns()
        {
            LoadChipoSpawns();
            UpdateMapGuide();
            CenterChipoPreview();
        }

        private void LoadChipoSpawns()
        {
            chosenSpawn = null;
            remainingChipoSpawns = null;
            chipoSpawns = NoGuidePoints;
            habitatOnly = false;
            if (chosenChipo != null && currentMap != null && points != null)
            {
                ExplorationArea area = ActiveChipoArea;
                chipoSpawns = points.Where(point => point.ChipoIds.Contains(chosenChipo.Id) && IsInChipoArea(point, area))
                    .GroupBy(point => point.Location)
                    .Select(group => group.OrderBy(point => point.ConditionalSpawnFor(chosenChipo.Id)).First()).ToArray();
                if (chipoSpawns.Length == 0)
                {
                    var habitats = new HashSet<string>(chosenChipo.Habitats[currentMap.Id], StringComparer.Ordinal);
                    chipoSpawns = points.Where(point => habitats.Contains(point.Id) && IsInChipoArea(point, area)).ToArray();
                    habitatOnly = chipoSpawns.Length != 0;
                }
            }
        }

        private WikiPoint ChipoTarget()
        {
            if (chosenSpawn != null) return chosenSpawn;
            if (chosenChipo == null) return null;
            var candidates = RemainingChipoSpawns().OrderBy(point => point.ConditionalSpawnFor(chosenChipo.Id));
            if (atlas.Current && atlas.Player.HasValue)
            {
                PointF origin = atlas.Player.Value;
                candidates = candidates.ThenBy(point => Similarity.Distance(point.Location, origin));
            }
            return candidates.FirstOrDefault();
        }

        private Tuple<string, string> ChipoRouteKey()
        {
            return currentMap == null || chosenChipo == null ? null : Tuple.Create(currentMap.Id, chosenChipo.Id);
        }

        private List<string> CompletedChipoSpawns()
        {
            Tuple<string, string> key = ChipoRouteKey();
            List<string> completed;
            return key != null && completedChipoRoutes.TryGetValue(key, out completed) ? completed : null;
        }

        private WikiPoint[] RemainingChipoSpawns()
        {
            if (habitatOnly) return chipoSpawns;
            if (remainingChipoSpawns != null) return remainingChipoSpawns;
            List<string> completed = CompletedChipoSpawns();
            remainingChipoSpawns = completed == null ? chipoSpawns :
                chipoSpawns.Where(point => !completed.Contains(point.Id)).ToArray();
            return remainingChipoSpawns;
        }

        private WikiPoint CurrentCapturableSpawn()
        {
            WikiPoint target = atlas.GuideTarget;
            List<string> completed = CompletedChipoSpawns();
            return IsChipoSection && !AccountActionRunning && !sceneChangePending && calibrationFrame == null &&
                chosenChipo != null && currentMap != null && target != null && !habitatOnly &&
                chipoSpawns.Contains(target) && target.ChipoIds.Contains(chosenChipo.Id) &&
                (completed == null || !completed.Contains(target.Id)) ? target : null;
        }

        private void CompleteCurrentChipoSpawn()
        {
            WikiPoint target = CurrentCapturableSpawn();
            if (target == null) return;
            List<string> completed = CompletedChipoSpawns();
            if (completed == null)
            {
                completed = new List<string>();
                completedChipoRoutes.Add(ChipoRouteKey(), completed);
            }
            completed.Add(target.Id);
            remainingChipoSpawns = null;
            chosenSpawn = null;
            centerChipo = true;
            UpdateMapGuide();
            CenterChipoPreview();
        }

        private void UndoChipoSpawn()
        {
            List<string> completed = CompletedChipoSpawns();
            if (completed == null || completed.Count == 0) return;
            string id = completed[completed.Count - 1];
            completed.RemoveAt(completed.Count - 1);
            if (completed.Count == 0) completedChipoRoutes.Remove(ChipoRouteKey());
            remainingChipoSpawns = null;
            chosenSpawn = habitatOnly ? null : chipoSpawns.FirstOrDefault(point => point.Id == id);
            centerChipo = chosenSpawn != null;
            UpdateMapGuide();
            CenterChipoPreview();
        }

        private void ResetChipoRoute()
        {
            Tuple<string, string> key = ChipoRouteKey();
            if (key == null || !completedChipoRoutes.Remove(key)) return;
            remainingChipoSpawns = null;
            chosenSpawn = null;
            centerChipo = true;
            UpdateMapGuide();
            CenterChipoPreview();
        }

        private void ToggleFavoriteChipo()
        {
            if (!mapToolsReady || chosenChipo == null) return;
            try { mapTools.ToggleFavoriteChipo(chosenChipo.Id); }
            catch (Exception error)
            {
                favoriteChipoError = "收藏保存失败。" + error.Message;
                ShowChipoStatus();
                return;
            }
            favoriteChipoError = null;
            ClearUnfavoritedChipoTarget();
            RefreshChipoList();
        }

        private bool ClearUnfavoritedChipoTarget()
        {
            if (!favoriteChiposOnly.Checked || chosenChipo == null || mapTools.IsFavoriteChipo(chosenChipo.Id)) return false;
            chosenChipo = null;
            centerChipo = false;
            browseSelectedChipo = false;
            UpdateChipoSpawns();
            return true;
        }

        private void ShowChipoActions()
        {
            favoriteChipo.Enabled = mapToolsReady && chosenChipo != null;
            favoriteChipo.Text = chosenChipo != null && mapTools.IsFavoriteChipo(chosenChipo.Id) ? "取消收藏" : "收藏奇波";
            completeChipoSpawn.Enabled = CurrentCapturableSpawn() != null;
            completeChipoSpawn.Text = GuideCompletionLabel();
            List<string> completed = CompletedChipoSpawns();
            undoChipoSpawn.Enabled = resetChipoRoute.Enabled = completed != null && completed.Count != 0;
            UpdateChipoProgressActions();
        }

        private void UpdateChipoProgressActions()
        {
            bool archive = IsHistoricalScannerProgress || IsStandaloneCatalogRun;
            bool accountPending = !IsCurrentChipoAccountVerified && mapTools.ScannerAccount != null;
            bool idle = !scannerReading && !AccountActionRunning;
            editCaught.Enabled = idle && mapToolsReady && CanEditManualChipoProgress && !archive && !accountPending &&
                chosenChipo != null && chosenChipo.RewardGoal > 0 &&
                chipoTiles.Controls.OfType<ChipoCard>().Any(card => card.Tag == chosenChipo);
            chooseScanner.Enabled = chipoCatalog != null && idle;
            refreshScanner.Enabled = chooseScanner.Enabled && scannerPath != null;
            returnToCurrentChipo.Available = CanReturnToCurrentChipoProgress;
            returnToCurrentChipo.Enabled = chooseScanner.Enabled;
        }

        private void CenterChipoPreview()
        {
            if (!centerChipo || !IsChipoSection || raster == null) return;
            WikiPoint target = ChipoTarget();
            if (target == null) return;
            centerChipo = false;
            if (!atlas.Current || !atlas.Follow) atlas.CenterAt(target.Location);
        }

        private void ShowChipoStatus()
        {
            if (!IsChipoSection) return;
            ShowChipoActions();
            if (chipoCatalog == null)
            {
                chipoSummary.Text = "奇波图鉴";
                chipoStatus.Text = catalogError ?? "正在读取公测图鉴…";
                chipoStoryHint.Text = "";
                return;
            }
            ExplorationArea area = ActiveChipoArea;
            string scope = favoriteChiposOnly.Checked ? "我的收藏" : allChipos.Checked ? "全部图鉴" : currentMap == null ? "正在读取地区" :
                area == null ? currentMap.Name : area.Name + (chipoAreaRoster.ContainsKey(area.Id) ? "" : " · 地图点位参考");
            bool waiting = area == null && !allChipos.Checked && !favoriteChiposOnly.Checked && Equals(chipoAreaPicker.SelectedItem, FollowArea);
            string summary = scope + " · " + chipoView.Length + " 种";
            string storyHint = null;
            if (chosenChipo != null)
            {
                WikiPoint target = ChipoTarget();
                storyHint = ChipoSpawnStory.Describe(chosenChipo, target, mapTools.MainStory);
                int completed = chipoSpawns.Length - RemainingChipoSpawns().Length;
                string pointsText = points == null && currentMap != null ? pointsStatus : chipoSpawns.Length == 0 ? "本区暂无核验刷新点" :
                    habitatOnly ? chipoSpawns.Length + " 处图鉴栖息地参考" :
                    completed == chipoSpawns.Length ? "当前范围本轮已抓完" :
                    "本轮已抓 " + completed + "/" + chipoSpawns.Length + " 处";
                if (target != null && target.ConditionalSpawnFor(chosenChipo.Id)) pointsText += " · 条件或随机分布";
                summary = (area != null || waiting || favoriteChiposOnly.Checked ? scope + " · " : "") + chosenChipo.Name + " · " + pointsText;
            }
            if (waiting) summary += " · 等待定位到子区";
            chipoSummary.Text = summary;
            if (chipoStoryHint.Text != (storyHint ?? ""))
            {
                chipoStoryHint.Text = storyHint ?? "";
                chipoDetails.SetToolTip(chipoStoryHint, storyHint);
            }
            string status = favoriteChipoError ?? chipoCorrectionError ?? scannerProblem ?? catalogRunFailure ?? liveRewardFailure ??
                (scannerReading ? "正在读取扫描档案…" : liveRewardStatus) ?? "";
            if (chipoStatus.Text != status)
            {
                chipoStatus.Text = status;
                chipoDetails.SetToolTip(chipoStatus, status.Length == 0 ? null : status);
            }
            string source = ScannerSourceDescription;
            if (chipoDetails.GetToolTip(chipoOptions) != (source ?? "")) chipoDetails.SetToolTip(chipoOptions, source);
        }

        private void SetEncounterAreas(ExplorationArea[] areas)
        {
            encounterAreas = areas;
            locatedEncounterArea = null;
            changingEncounterAreas = true;
            try
            {
                FillAreaPicker(encounterAreaPicker, areas);
                encounterAreaPicker.Enabled = areas.Length != 0;
                FillAreaPicker(chipoAreaPicker, areas);
                EnableChipoAreaControls();
            }
            finally { changingEncounterAreas = false; }
        }

        private static void FillAreaPicker(ComboBox picker, ExplorationArea[] areas)
        {
            picker.BeginUpdate();
            try
            {
                picker.Items.Clear();
                if (areas.Length != 0)
                {
                    picker.Items.Add(FollowArea);
                    picker.Items.AddRange(areas);
                }
                picker.Items.Add(WholeMap);
                picker.SelectedIndex = 0;
            }
            finally { picker.EndUpdate(); }
        }

        private void UpdateEncounterArea()
        {
            bool positioned = Fresh && atlas.Current && atlas.Player.HasValue;
            if (encounterAreas.Length != 0 && positioned)
                locatedEncounterArea = ExplorationArea.AtPosition(encounterAreas, atlas.Player.Value, locatedEncounterArea);
            ExplorationArea area = null;
            bool waiting = false;
            if (section == Section.Encounter)
            {
                bool automaticArea = Equals(encounterAreaPicker.SelectedItem, FollowArea);
                area = automaticArea ? (positioned ? locatedEncounterArea : null) : encounterAreaPicker.SelectedItem as ExplorationArea;
                waiting = automaticArea && area == null;
            }
            atlas.SetHighlightedArea(IsChipoSection ? ActiveChipoArea : area, section == Section.Encounter);
            if (chosen != null && chosen.IsReferencePoint && !atlas.PointShown(chosen)) ClearMapSelection();
            displayedEncounterArea = area;
            waitingForEncounterArea = waiting;
        }

        private void ShowEncounterAreaProgress(IEnumerable<WikiPoint> scoped)
        {
            if (points == null || currentMap == null || waitingForEncounterArea || !storeReady)
            {
                foreach (EncounterFilterTile tile in encounterKinds) tile.SetCount("—");
                encounterAreaProgress.Text = points == null || currentMap == null ? (string.IsNullOrEmpty(pointsStatus) ? "正在读取奇遇点位。" : pointsStatus) :
                    !storeReady ? "等待本机奇遇进度。" :
                    Fresh && atlas.Current ? "当前位置暂无唯一子区，请手选子区。" : "等待角色定位以确定子区。";
                return;
            }
            string areaName = displayedEncounterArea == null ? currentMap.Name + "全图" : displayedEncounterArea.Name;
            string scopeNote = encounterAreas.Length == 0 && currentMap.Id != WikiClient.MapIds[0] ? " · 子区未载入" : "";
            int completed = 0, total = 0;
            foreach (EncounterFilterTile tile in encounterKinds)
            {
                WikiPoint[] category = scoped.Where(point => point.EncounterKind == (WikiFeature)tile.Tag).ToArray();
                int count = category.Count(IsCompleted);
                tile.SetCount(count + "/" + category.Length);
                completed += count;
                total += category.Length;
            }
            encounterAreaProgress.Text = areaName + " · 本机已确认 " + completed + "/" + total + scopeNote;
        }

        private void UpdateMapGuide()
        {
            UpdateEncounterArea();
            if (IsChipoSection)
            {
                ExplorationArea area = ActiveChipoArea;
                if (area != displayedChipoArea)
                {
                    displayedChipoArea = area;
                    if (chosenChipo != null && area != null && !ChipoSpeciesInArea(area).Contains(chosenChipo.Id))
                    {
                        chosenChipo = null;
                        centerChipo = false;
                    }
                    chipoPage = 0;
                    RefreshChipoList();
                    WikiPoint previousSpawn = chosenSpawn;
                    LoadChipoSpawns();
                    if (previousSpawn != null && RemainingChipoSpawns().Contains(previousSpawn)) chosenSpawn = previousSpawn;
                }
                WikiPoint chipoTarget = ChipoTarget();
                atlas.SetEncounterDisplay(0, false);
                string speciesId = chosenChipo == null ? null : chosenChipo.Id;
                Rectangle portrait = Rectangle.Empty;
                if (speciesId != null) portraitCells.TryGetValue(speciesId, out portrait);
                atlas.SetGuide(RemainingChipoSpawns(), chipoTarget, speciesId, habitatOnly, chipoPortraits, portrait);
                ShowMapChrome();
                ShowChipoStatus();
                SyncEncounterHotkey();
                return;
            }
            WikiPoint target = null;
            IEnumerable<WikiPoint> scoped = displayedEncounterArea == null ? encounterPoints.Concat(referencePoints) :
                encounterPoints.Where(point => point.AreaId == displayedEncounterArea.Id)
                    .Concat(referencePoints.Where(point => displayedEncounterArea.Contains(point.Location)));
            bool encounters = section == Section.Encounter;
            int checkedKinds = 0;
            if (encounters)
            {
                foreach (EncounterFilterTile tile in encounterKinds)
                    if (tile.Checked) checkedKinds |= 1 << (int)tile.Tag;
                ShowEncounterAreaProgress(scoped);
            }
            atlas.SetEncounterDisplay(encounters ? (int?)checkedKinds : null, encounters);
            if (section == Section.Encounter && nearbyEncounters.Checked)
            {
                var kinds = new HashSet<WikiFeature>(encounterKinds.Where(option => option.Checked).Select(option => (WikiFeature)option.Tag));
                if (kinds.Count == 0) encounterGuideText = "请勾选要找的奇遇类型。";
                else if (points == null || currentMap == null) encounterGuideText = "奇遇点位尚未就绪。";
                else if (!storeReady) encounterGuideText = "需要先读取本机完成记录。";
                else if (sceneChangePending) encounterGuideText = "等待场景切换完成后恢复指引。";
                else if (!atlas.Current || !atlas.Player.HasValue || !Fresh) encounterGuideText = "等待角色定位后指引最近点位。";
                else if (waitingForEncounterArea) encounterGuideText = "请选择要探索的子区后开始指引。";
                else
                {
                    Func<WikiPoint, bool> aerial = onlyAerial.Checked ? (Func<WikiPoint, bool>)(point => mapTools.IsAerial(currentMap.Id, point.Id)) : null;
                    target = NearestEncounter(scoped.Where(atlas.PointShown),
                        atlas.Player.Value, kinds, IsCompleted, aerial);
                    encounterGuideText = target == null ? EncounterEmptyGuide(scoped, kinds, aerial) :
                        "最近未完成 · " + target.FeatureLabel + " · " + target.Name;
                }
            }
            atlas.SetGuide(NoGuidePoints, target);
            if (encounters && ((chosen != null && chosen.FeatureLabel != null && !atlas.PointShown(chosen)) ||
                (atlas.SelectedLocal != null && !atlas.ShowsLocalEncounter(atlas.SelectedLocal)))) ClearMapSelection();
            ShowMapChrome();
            UpdateEncounterHint();
        }

        private string EncounterEmptyGuide(IEnumerable<WikiPoint> scoped, HashSet<WikiFeature> kinds, Func<WikiPoint, bool> aerial)
        {
            WikiPoint[] selected = scoped.Where(point => kinds.Contains(point.EncounterKind)).ToArray();
            if (selected.Length == 0) return "当前范围没有所选类型的点位。";
            WikiPoint[] unfinished = selected.Where(point => !IsCompleted(point)).ToArray();
            if (unfinished.Length == 0) return "当前范围内所选类型的点位均已完成。";
            WikiPoint[] candidates = aerial == null ? unfinished : unfinished.Where(aerial).ToArray();
            if (candidates.Length == 0) return "未完成点位中没有已标注的空中奇遇。";
            return "当前范围没有可指引的未完成点位。";
        }

        internal static WikiPoint NearestEncounter(IEnumerable<WikiPoint> source, PointF player, HashSet<WikiFeature> kinds,
            Func<WikiPoint, bool> completed, Func<WikiPoint, bool> aerial)
        {
            WikiPoint closest = null;
            double best = double.PositiveInfinity;
            foreach (WikiPoint point in source)
            {
                if (!kinds.Contains(point.EncounterKind) || completed(point) || (aerial != null && !aerial(point))) continue;
                double distance = Similarity.Distance(player, point.Location);
                if (distance < best) { closest = point; best = distance; }
            }
            return closest;
        }

        private void SetAirMarking(bool enabled)
        {
            if (enabled && choosingIcon) CancelChoice();
            pickingAir = enabled;
            mapCompletionSelection = false;
            atlas.SelectedLocal = null;
            markAir.Text = enabled ? "完成标注" : "标注空中";
            atlas.SelectingEncounter = enabled || choosingIcon;
            ShowAerialMarkers();
            actionStatus.Text = enabled ? "点左侧地图上的奇遇切换空中标注。" : "";
            UpdateMapTarget();
        }

        private void ShowAerialMarkers()
        {
            IEnumerable<string> keys = Enumerable.Empty<string>();
            if (section == Section.Encounter && currentMap != null)
                keys = encounterPoints.Where(point => mapTools.IsAerial(currentMap.Id, point.Id)).Select(point => point.Id);
            atlas.SetAerialMarkers(keys);
        }

        private void MarkAerialPoint(WikiPoint point)
        {
            if (!mapToolsReady || point == null || point.Feature == WikiFeature.None || IsCompleted(point))
            {
                actionStatus.Text = "请点左侧地图上的未完成奇遇。";
                return;
            }
            bool enabled = !mapTools.IsAerial(currentMap.Id, point.Id);
            try
            {
                mapTools.SetAerial(currentMap.Id, point.Id, enabled);
                actionStatus.Text = (enabled ? "已标为空中 · " : "已取消空中标注 · ") + point.Name;
                ShowAerialMarkers();
                UpdateMapGuide();
            }
            catch (Exception error) { actionStatus.Text = "空中标注保存失败。" + error.Message; }
        }

        private void EditChipoProgress()
        {
            ChipoSpecies species = chosenChipo;
            if (!editCaught.Enabled || species == null) return;
            int epoch = rewardEpoch;
            string account = rewardAccount;
            ChipoProgressView progress = EffectiveChipoProgress(species);
            string current = ChipoProgressDetails(species, progress);
            if (progress.Source == "实时到账") current += Environment.NewLine + "卡片采用实时到账，手动值保存在本机供核对。";
            const int dialogWidth = 460;
            int detailsHeight = TextRenderer.MeasureText(current, Font, new Size(dialogWidth - 24, int.MaxValue),
                TextFormatFlags.WordBreak | TextFormatFlags.NoPrefix).Height + 12;
            using (var dialog = SmallDialog("修正次数 · " + species.Label, dialogWidth, detailsHeight + 119))
            {
                var details = new Label { Text = current, Dock = DockStyle.Top, Height = detailsHeight,
                    Padding = new Padding(0, 0, 0, 8), UseMnemonic = false };
                var values = Combo("已星结次数");
                values.Dock = DockStyle.Top;
                values.Items.Add("清除手动修正，使用自动读数");
                for (int count = 0; count <= species.RewardGoal; count++) values.Items.Add("已计 " + count + " 次 · 剩 " + (species.RewardGoal - count) + " 次");
                ScannedChipo savedManual = ChipoManualRecord(species, DisplayManualChipoCount(species));
                values.SelectedIndex = savedManual == null ? 0 : species.RewardGoal - (int)savedManual.Remaining.Value + 1;
                var label = TextLabel("已计星结次数", 23);
                label.Dock = DockStyle.Top;
                AddDialogButtons(dialog);
                dialog.Controls.Add(values);
                dialog.Controls.Add(label);
                dialog.Controls.Add(details);
                if (dialog.ShowDialog(this) != DialogResult.OK) return;
                if (epoch != rewardEpoch || account != rewardAccount || !editCaught.Enabled)
                {
                    chipoCorrectionError = "游戏会话或档案已变化，请重新打开「修正次数」。";
                    ShowChipoStatus();
                    return;
                }
                int? countValue = values.SelectedIndex == 0 ? null : (int?)(values.SelectedIndex - 1);
                try
                {
                    SaveManualChipoCount(species, countValue);
                    chipoCorrectionError = null;
                    RefreshChipoList();
                }
                catch (Exception error)
                {
                    chipoCorrectionError = "星结进度保存失败。" + error.Message;
                    ShowChipoStatus();
                }
            }
        }

        private void ConfirmLevels(int? stars, int? home, string note)
        {
            using (var dialog = SmallDialog("账号等级", 398, 170))
            {
                var summary = TextLabel(note, 55);
                summary.Dock = DockStyle.Top;
                summary.TextAlign = ContentAlignment.TopLeft;
                var starInput = new TextBox { Text = EditableLevel(stars), Width = 64, MaxLength = 3, AccessibleName = "星识等级" };
                var homeInput = new TextBox { Text = EditableLevel(home), Width = 64, MaxLength = 3, AccessibleName = "家园等级" };
                var starLabel = TextLabel("星识等级", 26); starLabel.AutoSize = true;
                var homeLabel = TextLabel("家园等级", 26); homeLabel.AutoSize = true;
                var inputs = Row(starLabel, starInput, homeLabel, homeInput);
                inputs.Dock = DockStyle.Top;
                Button accept = AddDialogButtons(dialog);
                accept.DialogResult = DialogResult.None;
                accept.Click += (s, e) =>
                {
                    int? nextStars, nextHome;
                    if (!TryLevel(starInput.Text, out nextStars) || !TryLevel(homeInput.Text, out nextHome))
                    {
                        summary.Text = "请输入 1 到 999 的整数等级。";
                        return;
                    }
                    if (nextStars.HasValue || nextHome.HasValue)
                    {
                        try
                        {
                            mapTools.SetLevels(nextStars ?? mapTools.StarLevel, nextHome ?? mapTools.HomeLevel);
                            informationStatus = "等级已手动更新。";
                        }
                        catch (Exception error) { summary.Text = "等级保存失败。" + error.Message; return; }
                    }
                    dialog.DialogResult = DialogResult.OK;
                };
                dialog.Controls.Add(inputs);
                dialog.Controls.Add(summary);
                dialog.ShowDialog(this);
                ShowLevels();
                ShowInformation();
            }
        }

        private static string EditableLevel(int? value)
        {
            return value.HasValue ? value.Value.ToString(CultureInfo.InvariantCulture) : "";
        }

        private static bool TryLevel(string text, out int? level)
        {
            level = null;
            if (string.IsNullOrWhiteSpace(text)) return true;
            int value;
            if (!int.TryParse(text.Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out value) || !MapToolState.IsLevel(value)) return false;
            level = value;
            return true;
        }

        private Form SmallDialog(string title, int width, int height)
        {
            return new Form { Text = title, ClientSize = new Size(width, height), StartPosition = FormStartPosition.CenterParent,
                BackColor = Theme.Paper, ForeColor = Theme.Ink, Font = Font, Padding = new Padding(12), TopMost = true,
                FormBorderStyle = FormBorderStyle.FixedDialog, ShowInTaskbar = false, MinimizeBox = false, MaximizeBox = false };
        }

        private static Button AddDialogButtons(Form dialog)
        {
            Button accept = Button("保存"), cancel = Button("取消");
            accept.DialogResult = DialogResult.OK;
            cancel.DialogResult = DialogResult.Cancel;
            dialog.AcceptButton = accept;
            dialog.CancelButton = cancel;
            var row = Row(accept, cancel);
            row.Dock = DockStyle.Bottom;
            dialog.Controls.Add(row);
            return accept;
        }
    }
}

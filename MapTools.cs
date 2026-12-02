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
        private readonly Label starLevel = TextLabel("—", 50), homeLevel = TextLabel("—", 50);
        private readonly TableLayoutPanel accountLevels = new TableLayoutPanel(), accountCommands = new TableLayoutPanel();
        private readonly Button readInformation = Button("自动读取"), rescanCatalog = Button("重新扫描图鉴");
        private readonly CheckBox nearbyEncounters = ToolCheck("最近未完成", true), onlyAerial = ToolCheck("仅空中奇遇"),
            showHiddenEncounters = ToolCheck("显示暂隐藏"), allChipos = ToolCheck("全部图鉴"), pendingChipos = ToolCheck("待补齐");
        private readonly ComboBox encounterAreaPicker = Combo("奇遇子区");
        private readonly Label encounterAreaProgress = TextLabel("", 44);
        private ExplorationArea[] encounterAreas = MapPointSet.NoAreas;
        private ExplorationArea locatedEncounterArea, displayedEncounterArea;
        private bool changingEncounterAreas, waitingForEncounterArea;
        private readonly EncounterFilterTile[] encounterKinds =
        {
            new EncounterFilterTile("解谜", WikiFeature.ChipoPuzzle), new EncounterFilterTile("挑战", WikiFeature.ExplorationChallenge),
            new EncounterFilterTile("乌咪", WikiFeature.Umi), new EncounterFilterTile("星律", WikiFeature.Astraxiom)
        };
        private readonly Button markAir = Button("标注空中"), refreshScanner = Button("刷新进度"),
            chooseScanner = Button("选择扫描记录"), editCaught = Button("记录星结");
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
        private Bitmap chipoPortraits, chipoNavigationIcon;
        private readonly Dictionary<string, Rectangle> portraitCells = new Dictionary<string, Rectangle>(StringComparer.Ordinal);
        private ChipoSpecies chosenChipo;
        private WikiPoint[] chipoSpawns = NoGuidePoints;
        private WikiPoint chosenSpawn;
        private bool habitatOnly, centerChipo, browseSelectedChipo, mapToolsReady, pickingAir, scannerReading, syncingChipoRegion;
        private string chipoPreviewMap, scannerPath, scannerLoadedPath, scannerProblem, catalogError, encounterGuideText;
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
            showHiddenEncounters.AccessibleDescription = "显示暂时未在小地图识别到的未完成奇遇";
            var options = Row(scopeLabel, encounterAreaPicker, nearbyEncounters, showHiddenEncounters, onlyAerial, markAir);
            options.Dock = DockStyle.Top;
            options.Name = "guideOptions";
            var kinds = Row(encounterKinds);
            kinds.Dock = DockStyle.Top;
            kinds.Name = "encounterFilterTiles";
            foreach (EncounterFilterTile kind in encounterKinds)
                kind.Artwork = () => atlas.FeatureIcon((WikiFeature)kind.Tag);
            var recordTitle = TextLabel("本机奇遇记录", 22);
            recordTitle.Dock = DockStyle.Top;
            recordTitle.Font = Theme.StrongFont;
            recordTitle.ForeColor = Theme.Ink;
            recordPane.Controls.Add(recordTitle);
            recordPane.Controls.Add(kinds);
            recordPane.Controls.Add(options);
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
            showHiddenEncounters.CheckedChanged += (s, e) => UpdateMapGuide();
            markAir.Click += (s, e) => SetAirMarking(!pickingAir);
        }

        private void BuildChipoPane()
        {
            chipoPane.Size = new Size(530, 170);
            chipoPane.Margin = Padding.Empty;
            chipoTiles.Dock = DockStyle.Fill;
            chipoTiles.WrapContents = false;
            chipoTiles.AccessibleName = "奇波列表";
            chipoStatus.Dock = DockStyle.Bottom;
            chipoStatus.AutoEllipsis = true;
            chipoStatus.TextChanged += (s, e) =>
            {
                chipoStatus.Visible = chipoStatus.Text.Length != 0;
                if (loaded && !closing) ShowLayout(dockedGameBounds);
            };
            chipoStatus.Visible = false;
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
                refreshScanner, chooseScanner, editCaught);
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
            chipoPane.Controls.Add(chipoStatus);
            chipoPane.Controls.Add(chipoToolbar);
            chipoAreaPicker.SelectedIndexChanged += (s, e) =>
            {
                if (!changingEncounterAreas && section == Section.Chipo) UpdateMapGuide();
            };
            allChipos.CheckedChanged += (s, e) =>
            {
                chipoPage = 0;
                EnableChipoAreaControls();
                if (section == Section.Chipo) UpdateMapGuide();
                RefreshChipoList();
            };
            pendingChipos.CheckedChanged += (s, e) => { chipoPage = 0; RefreshChipoList(); };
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
            chipoQuery.TextChanged += (s, e) => { chipoPage = 0; RefreshChipoList(); };
            refreshScanner.Click += (s, e) => ReadScannerProgress(chooseFile: false, silentIfMissing: false);
            chooseScanner.Click += (s, e) => ReadScannerProgress(chooseFile: true, silentIfMissing: false);
            editCaught.Click += (s, e) => EditChipoProgress();
        }

        private void SizeMapTools(int usable, int paneHeight)
        {
            int recordWidth = choosingIcon && usable >= 660 ? usable - miniPane.Width - miniPane.Margin.Horizontal - 12 : usable;
            int filterColumns = recordWidth >= 500 ? 4 : 2;
            foreach (EncounterFilterTile tile in encounterKinds)
                tile.Size = new Size(recordWidth / filterColumns - tile.Margin.Horizontal, 52);
            progressStatus.Height = Math.Max(Font.Height + 6, 28);
            encounterHint.Height = Math.Max(Font.Height + 8, recordWidth < 440 ? 38 : 23);
            chipoStatus.Height = Math.Max(22, Font.Height + 4);
            int minimumRecords = RowHeight(recordPane.Controls["guideOptions"], recordWidth) +
                RowHeight(recordPane.Controls["encounterFilterTiles"], recordWidth) +
                RowHeight(recordPane.Controls["recordActions"], recordWidth) + 22 +
                (progressStatus.Text.Length == 0 ? 0 : progressStatus.Height) + encounterHint.Height + Math.Max(25, records.ItemHeight);
            recordPane.Size = new Size(recordWidth, Math.Max(paneHeight, minimumRecords));
            Control filters = chipoToolbar.Controls["chipoFilters"];
            Control pager = chipoToolbar.Controls["chipoPager"];
            Size pagerSize = pager.GetPreferredSize(Size.Empty);
            int pagerWidth = Math.Max(113, pagerSize.Width);
            bool narrowChipoToolbar = usable - pagerWidth < 252;
            chipoToolbar.SetCellPosition(pager, new TableLayoutPanelCellPosition(narrowChipoToolbar ? 0 : 1, narrowChipoToolbar ? 1 : 0));
            chipoToolbar.SetColumnSpan(filters, narrowChipoToolbar ? 2 : 1);
            chipoToolbar.SetColumnSpan(pager, narrowChipoToolbar ? 2 : 1);
            chipoToolbar.ColumnStyles[1].Width = pagerWidth;
            int pagerHeight = narrowChipoToolbar ? Math.Max(32, pagerSize.Height) : 0;
            chipoToolbar.RowStyles[1].Height = pagerHeight;
            int filterWidth = narrowChipoToolbar ? usable : usable - pagerWidth;
            chipoQuery.Width = Math.Max(82, Math.Min(160, filterWidth - 55));
            chipoRegion.Width = Math.Max(82, Math.Min(128, filterWidth - 15));
            chipoAreaPicker.Width = Math.Min(138, filterWidth - previousChipoArea.Width - nextChipoArea.Width - 12);
            chipoToolbar.Height = Math.Max(36, RowHeight(filters, filterWidth)) + pagerHeight;
            int cardHeight = Math.Max(150, Theme.DetailFont.Height * 2 + 110);
            int statusHeight = chipoStatus.Text.Length == 0 ? 0 : chipoStatus.Height;
            chipoPane.Size = new Size(usable, Math.Max(paneHeight, chipoToolbar.Height + cardHeight + statusHeight));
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
                if (section == Section.Chipo) RenderChipoPage();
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
                Rectangle mascot;
                if (portraitCells.TryGetValue("500023", out mascot))
                    chipoNavigationIcon = chipoPortraits.Clone(mascot, System.Drawing.Imaging.PixelFormat.Format32bppArgb);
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
            if (chipoNavigationIcon != null) chipoNavigationIcon.Dispose();
            if (chipoPortraits != null) chipoPortraits.Dispose();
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
            try { if (path == null) path = ScannerProgress.FindDefault(); }
            catch (IOException error) { scannerProblem = "查找扫描记录失败。" + error.Message; }
            if (chooseFile || (path == null && !silentIfMissing))
            {
                using (var chooser = new OpenFileDialog { Title = "选择星原工具箱扫描记录", Filter = "扫描记录 (*.sqlite3)|*.sqlite3",
                    FileName = path ?? ScannerProgress.DatabaseName })
                {
                    if (chooser.ShowDialog(this) != DialogResult.OK) return;
                    path = chooser.FileName;
                }
                scannerPath = path;
                if (mapToolsReady)
                {
                    try { mapTools.SetScannerPath(path); }
                    catch (Exception error) { System.Diagnostics.Trace.TraceWarning("无法保存扫描记录位置。{0}", error.Message); }
                }
            }
            if (path == null) { RefreshChipoList(); return; }
            scannerReading = true;
            UpdateAccountButtons();
            scannerProblem = null;
            if (!string.Equals(scannerLoadedPath, path, StringComparison.OrdinalIgnoreCase)) scannerProgress.Clear();
            RefreshChipoList();
            try
            {
                Dictionary<string, ScannedChipo> result = await Task.Run(() => ScannerProgress.Read(path, chipoCatalog));
                if (closing) return;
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
                    allChipos.Checked || entry.InRegion(map)) &&
                (!pendingChipos.Checked || NeedsStarbonds(entry)) &&
                (query.Length == 0 || entry.Name.IndexOf(query, StringComparison.CurrentCultureIgnoreCase) >= 0 ||
                    entry.Number.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0 || entry.Number == number))
                .OrderByDescending(entry => entry.InRegion(map));
        }

        private ExplorationArea ActiveChipoArea
        {
            get
            {
                if (allChipos.Checked) return null;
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
            chipoAreaPicker.Enabled = encounterAreas.Length != 0 && !allChipos.Checked;
            previousChipoArea.Enabled = nextChipoArea.Enabled = chipoAreaPicker.Enabled;
        }

        private void StepChipoArea(int direction)
        {
            int count = encounterAreas.Length;
            if (count == 0 || allChipos.Checked) return;
            int index = Array.IndexOf(encounterAreas, ActiveChipoArea);
            int next = index < 0 ? (direction > 0 ? 0 : count - 1) : (index + direction + count) % count;
            chipoAreaPicker.SelectedItem = encounterAreas[next];
        }

        private bool NeedsStarbonds(ChipoSpecies species)
        {
            if (species.RewardGoal == 0) return false;
            int? local = mapTools.Caught(species.Id);
            if (local.HasValue) return local.Value >= 0 && local.Value < species.RewardGoal;
            ScannedChipo progress;
            return scannerProgress.TryGetValue(species.Id, out progress) &&
                (progress.Status == "undiscovered" || progress.Status == "remaining");
        }

        private bool FinishedStarbonds(ChipoSpecies species)
        {
            int? local = mapTools.Caught(species.Id);
            if (local.HasValue) return species.RewardGoal > 0 && local.Value == species.RewardGoal;
            ScannedChipo progress;
            return scannerProgress.TryGetValue(species.Id, out progress) && progress.Status == "completed";
        }

        private string ChipoProgress(ChipoSpecies species)
        {
            int? local = mapTools.Caught(species.Id);
            ScannedChipo recorded;
            scannerProgress.TryGetValue(species.Id, out recorded);
            if (local.HasValue)
                return "手动 · " + MapToolState.DescribeCatch(local) + (recorded == null ? "" : "\n扫描 · " + recorded.Description);
            if (recorded != null) return recorded.Description;
            return species.RewardGoal == 0 ? "无星结奖励" : "进度未记录";
        }

        private void RefreshChipoList()
        {
            if (section == Section.Information) { ShowInformation(); return; }
            if (section != Section.Chipo) return;
            SyncChipoRegions();
            chipoView = VisibleChipos().ToArray();
            RenderChipoPage();
            refreshScanner.Enabled = chooseScanner.Enabled = chipoCatalog != null && !scannerReading;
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
                foreach (Control old in chipoTiles.Controls.Cast<Control>().ToArray())
                {
                    chipoDetails.SetToolTip(old, null);
                    old.Dispose();
                }
                foreach (ChipoSpecies item in chipoView.Skip(chipoPage * chiposPerPage).Take(chiposPerPage))
                {
                    Rectangle portrait;
                    portraitCells.TryGetValue(item.Id, out portrait);
                    Color badge = FinishedStarbonds(item) ? Color.FromArgb(228, 241, 228) :
                        NeedsStarbonds(item) ? Theme.PaleTeal : Theme.DisabledFill;
                    Color ink = FinishedStarbonds(item) ? Color.FromArgb(42, 88, 63) : Theme.Teal;
                    string description = ChipoProgress(item);
                    var entry = new ChipoCard(item, description, badge, ink, chipoPortraits, portrait);
                    entry.Size = new Size(chipoCardWidth, chipoCardHeight);
                    HighlightChipo(entry);
                    entry.Click += (s, e) => SelectChipo(item);
                    chipoTiles.Controls.Add(entry);
                    chipoDetails.SetToolTip(entry, item.Label + "\n" + description);
                    if (item == focusedSpecies) restoredFocus = entry;
                }
                if (pages == 0 && chipoCatalog != null)
                {
                    var empty = TextLabel(pendingChipos.Checked ? "没有符合筛选的已确认待补齐奇波。" : "没有符合当前范围和搜索条件的奇波。", 33);
                    empty.AutoSize = true;
                    empty.Margin = new Padding(1, 10, 0, 0);
                    chipoTiles.Controls.Add(empty);
                }
            }
            finally { chipoTiles.ResumeLayout(true); }
            editCaught.Enabled = mapToolsReady && chosenChipo != null && chosenChipo.RewardGoal != 0 &&
                chipoTiles.Controls.OfType<ChipoCard>().Any(card => card.Tag == chosenChipo);
            if (focusedSpecies != null)
            {
                if (restoredFocus != null) restoredFocus.Focus();
                else chipoQuery.Focus();
            }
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
            tile.AccessibleDescription = tile.Selected ? "当前地图目标" : "在地图显示刷新点";
            tile.Invalidate();
        }

        private void SelectChipo(ChipoSpecies species)
        {
            chosenChipo = species;
            chosenSpawn = null;
            centerChipo = true;
            browseSelectedChipo = true;
            foreach (ChipoCard tile in chipoTiles.Controls.OfType<ChipoCard>()) HighlightChipo(tile);
            editCaught.Enabled = mapToolsReady && species.RewardGoal != 0;
            StartLiveCapture();
            if (!BrowseSelectedChipoRegion()) UpdateChipoSpawns();
        }

        private bool BrowseSelectedChipoRegion()
        {
            if (!browseSelectedChipo || section != Section.Chipo || currentMap == null) return false;
            browseSelectedChipo = false;
            bool exactHere = points == null ? chosenChipo.SpawnRegions.Contains(currentMap.Id) :
                points.Any(point => point.ChipoIds.Contains(chosenChipo.Id));
            if (exactHere || chosenChipo.Habitats[currentMap.Id].Any() ||
                (!allChipos.Checked && chosenChipo.Regions.Contains(currentMap.Id))) return false;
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
            var candidates = chipoSpawns.OrderBy(point => point.ConditionalSpawnFor(chosenChipo.Id));
            if (atlas.Current && atlas.Player.HasValue)
            {
                PointF origin = atlas.Player.Value;
                candidates = candidates.ThenBy(point => Similarity.Distance(point.Location, origin));
            }
            return candidates.FirstOrDefault();
        }

        private void CenterChipoPreview()
        {
            if (!centerChipo || section != Section.Chipo || raster == null) return;
            WikiPoint target = ChipoTarget();
            if (target == null) return;
            centerChipo = false;
            if (!atlas.Current || !atlas.Follow) atlas.CenterAt(target.Location);
        }

        private void ShowChipoStatus()
        {
            if (section != Section.Chipo) return;
            if (chipoCatalog == null)
            {
                chipoSummary.Text = "奇波图鉴";
                chipoStatus.Text = catalogError ?? "正在读取公测图鉴…";
                return;
            }
            ExplorationArea area = ActiveChipoArea;
            string scope = allChipos.Checked ? "全部图鉴" : currentMap == null ? "正在读取地区" :
                area == null ? currentMap.Name : area.Name + (chipoAreaRoster.ContainsKey(area.Id) ? "" : " · 地图点位参考");
            bool waiting = area == null && !allChipos.Checked && Equals(chipoAreaPicker.SelectedItem, FollowArea);
            string summary = scope + " · " + chipoView.Length + " 种";
            if (chosenChipo != null)
            {
                WikiPoint target = ChipoTarget();
                string pointsText = points == null && currentMap != null ? pointsStatus : target == null ? "本区暂无核验刷新点" :
                    habitatOnly ? chipoSpawns.Length + " 处图鉴栖息地参考" : chipoSpawns.Length + " 处刷新点";
                if (target != null && target.ConditionalSpawnFor(chosenChipo.Id)) pointsText += " · 条件或随机分布";
                summary = (area != null || waiting ? scope + " · " : "") + chosenChipo.Name + " · " + pointsText;
            }
            if (waiting) summary += " · 等待定位到子区";
            chipoSummary.Text = summary;
            chipoStatus.Text = scannerProblem ?? (scannerReading ? "正在读取扫描记录…" : "");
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
            if (encounterAreas.Length != 0 && Fresh && atlas.Current && atlas.Player.HasValue)
                locatedEncounterArea = ExplorationArea.AtPosition(encounterAreas, atlas.Player.Value, locatedEncounterArea);
            ExplorationArea area = null;
            bool waiting = false;
            if (section == Section.Encounter)
            {
                bool automaticArea = Equals(encounterAreaPicker.SelectedItem, FollowArea);
                area = automaticArea ? locatedEncounterArea : encounterAreaPicker.SelectedItem as ExplorationArea;
                waiting = automaticArea && area == null;
            }
            atlas.SetHighlightedArea(section == Section.Chipo ? ActiveChipoArea : area, section == Section.Encounter);
            if (area == displayedEncounterArea && waiting == waitingForEncounterArea) return;
            displayedEncounterArea = area;
            waitingForEncounterArea = waiting;
            if (atlas.SelectedLocal != null && (waiting || !atlas.ShowsLocalEncounter(atlas.SelectedLocal)))
            {
                atlas.SelectedLocal = null;
                if (actionStatus.Text == mapSelection.Text) actionStatus.Text = "";
                mapSelection.Text = "";
            }
            if (section == Section.Encounter && chosen != null && chosen.Feature != WikiFeature.None &&
                (waiting || (area != null && chosen.AreaId != area.Id)))
            {
                chosen = atlas.Selected = null;
                if (actionStatus.Text == mapSelection.Text) actionStatus.Text = "";
                mapSelection.Text = "";
            }
            RefreshEncounterRecordList();
        }

        private bool EncounterRecordInArea(Encounter record)
        {
            if (displayedEncounterArea == null) return true;
            string key = record.WikiPointKey ?? record.Key;
            WikiPoint point = encounterPoints.FirstOrDefault(candidate => candidate.Id == key) ??
                encounterPoints.FirstOrDefault(candidate => candidate.Keys.Contains(key));
            return point != null ? point.AreaId == displayedEncounterArea.Id : displayedEncounterArea.Contains(record.Location);
        }

        private void ShowEncounterAreaProgress(IEnumerable<WikiPoint> scoped)
        {
            if (points == null || waitingForEncounterArea || !storeReady)
            {
                foreach (EncounterFilterTile tile in encounterKinds) tile.SetCount("—");
                encounterAreaProgress.Text = points == null ? (string.IsNullOrEmpty(pointsStatus) ? "正在读取奇遇点位。" : pointsStatus) :
                    !storeReady ? "等待本机奇遇进度。" :
                    Fresh && atlas.Current ? "当前位置暂无唯一子区，请手选子区。" : "等待角色定位以确定子区。";
                return;
            }
            string areaName = displayedEncounterArea == null ? currentMap.Name + "全图" : displayedEncounterArea.Name;
            string scopeNote = encounterAreas.Length == 0 && currentMap.Id != WikiClient.MapIds[0] ? " · 子区未载入" : "";
            int completed = 0, total = 0;
            foreach (EncounterFilterTile tile in encounterKinds)
            {
                WikiPoint[] category = scoped.Where(point => point.Feature == (WikiFeature)tile.Tag).ToArray();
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
            if (section == Section.Chipo)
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
                    if (previousSpawn != null && chipoSpawns.Contains(previousSpawn)) chosenSpawn = previousSpawn;
                }
                WikiPoint chipoTarget = ChipoTarget();
                atlas.SetEncounterDisplay(0, false);
                string speciesId = chosenChipo == null ? null : chosenChipo.Id;
                Rectangle portrait = Rectangle.Empty;
                if (speciesId != null) portraitCells.TryGetValue(speciesId, out portrait);
                atlas.SetGuide(chipoSpawns, chipoTarget, speciesId, habitatOnly, chipoPortraits, portrait);
                ShowMapChrome();
                ShowChipoStatus();
                return;
            }
            WikiPoint target = null;
            IEnumerable<WikiPoint> scoped = displayedEncounterArea == null ? encounterPoints :
                encounterPoints.Where(point => point.AreaId == displayedEncounterArea.Id);
            bool encounters = section == Section.Encounter;
            int checkedKinds = 0;
            if (encounters)
            {
                foreach (EncounterFilterTile tile in encounterKinds)
                    if (tile.Checked) checkedKinds |= 1 << (int)tile.Tag;
                ShowEncounterAreaProgress(scoped);
            }
            atlas.SetEncounterDisplay(encounters ? (int?)checkedKinds : null, encounters, encounters && showHiddenEncounters.Checked);
            if (section == Section.Encounter && nearbyEncounters.Checked)
            {
                var kinds = new HashSet<WikiFeature>(encounterKinds.Where(option => option.Checked).Select(option => (WikiFeature)option.Tag));
                if (kinds.Count == 0) encounterGuideText = "请勾选要找的奇遇类型。";
                else if (!storeReady) encounterGuideText = "需要先读取本机完成记录。";
                else if (!atlas.Current || !atlas.Player.HasValue || !Fresh) encounterGuideText = "等待角色定位后指引最近点位。";
                else if (waitingForEncounterArea) encounterGuideText = "请选择要探索的子区后开始指引。";
                else
                {
                    target = NearestEncounter(scoped.Where(point => !atlas.TemporarilyHidden(point)), atlas.Player.Value, kinds, IsCompleted,
                        onlyAerial.Checked ? (Func<WikiPoint, bool>)(point => mapTools.IsAerial(currentMap.Id, point.Id)) : null);
                    encounterGuideText = target == null ? (onlyAerial.Checked ? "本区暂无可指引的已标注空中奇遇。" :
                        "本区暂无可指引的未完成奇遇。") : "最近未完成 · " + target.FeatureLabel + " · " + target.Name;
                }
            }
            atlas.SetGuide(NoGuidePoints, target);
            ShowMapChrome();
            UpdateEncounterHint();
        }

        internal static WikiPoint NearestEncounter(IEnumerable<WikiPoint> source, PointF player, HashSet<WikiFeature> kinds,
            Func<WikiPoint, bool> completed, Func<WikiPoint, bool> aerial)
        {
            WikiPoint closest = null;
            double best = double.PositiveInfinity;
            foreach (WikiPoint point in source)
            {
                if (!kinds.Contains(point.Feature) || completed(point) || (aerial != null && !aerial(point))) continue;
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
            if (species == null || species.RewardGoal == 0 || !mapToolsReady) return;
            using (var dialog = SmallDialog(species.Label, 310, 119))
            {
                var values = Combo("已星结次数");
                values.Dock = DockStyle.Top;
                values.Items.Add("使用扫描记录");
                for (int count = 0; count <= species.RewardGoal; count++) values.Items.Add(MapToolState.DescribeCatch(count));
                values.SelectedIndex = mapTools.Caught(species.Id).GetValueOrDefault(-1) + 1;
                AddDialogButtons(dialog);
                dialog.Controls.Add(values);
                if (dialog.ShowDialog(this) != DialogResult.OK) return;
                int? countValue = values.SelectedIndex == 0 ? null : (int?)(values.SelectedIndex - 1);
                try
                {
                    mapTools.SetCaught(species.Id, countValue);
                    RefreshChipoList();
                }
                catch (Exception error) { chipoStatus.Text = "星结进度保存失败。" + error.Message; }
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

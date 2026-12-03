using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace StarbondMap
{
    internal static class SelfTest
    {
        internal static int Run(string report)
        {
            var result = new StringBuilder();
            int failures = 0;
            foreach (var check in new[]
            {
                Tuple.Create("同地标校准与无效间距", (Action)CheckCalibration),
                Tuple.Create("实际帧位移、变速折返、越界重定位与锚点", (Action)CheckMotion),
                Tuple.Create("小地图受背景光影与青蓝提示干扰时的地形重定位", (Action)CheckTerrainContrast),
                Tuple.Create("不同显示 DPI 下的地图瓦片像素对齐", (Action)CheckOverviewTiles),
                Tuple.Create("细节瓦片失败分类、重试上限与重返视野恢复", (Action)TileRetryRegression.Check),
                Tuple.Create("传送锚点圆外相似画面的排除", (Action)CheckAnchorBoundary),
                Tuple.Create("自动识别命名传送落点与歧义排除", (Action)CheckAutomaticAnchor),
                Tuple.Create("默认视野与小地图等宽", (Action)CheckMinimapScale),
                Tuple.Create("跟随平滑过渡和传送直接定位", (Action)CheckSmoothFollow),
                Tuple.Create("传送图案与普通小点的显示和选中", (Action)CheckPointIcons),
                Tuple.Create("同版阅读物和固定宝箱的覆盖、筛选与选中", (Action)CheckReferencePoints),
                Tuple.Create("角色三角朝向和颜色信号缺失", (Action)CheckPlayerHeading),
                Tuple.Create("小地图亮环微调、尺寸归一与固定截取回退", (Action)CheckMinimapCrop),
                Tuple.Create("图标样本、缺失、出视野和旋转", (Action)CheckIconObservation),
                Tuple.Create("静止画面长期缺少图标时保留本机标记", (Action)CheckRepeatedEncounter),
                Tuple.Create("短失配恢复、快速采样与定位历史", (Action)CheckTrackingCadence),
                Tuple.Create("短时中断后优先在当前位置附近重找", (Action)CheckNearbyReacquisition),
                Tuple.Create("加载页识别、暂停匹配与等待新小地图", (Action)CheckLoadingScreen),
                Tuple.Create("从未看见、远处或定位中断时保留未完成标记", (Action)CheckAutomaticEncounter),
                Tuple.Create("星律小圈专属，其他奇遇按普通范围确认图标消失", (Action)CheckNearbyEncounterDisappearance),
                Tuple.Create("星律轮廓与相似地形区分", (Action)CheckAstraxiomOutline),
                Tuple.Create("星律超出图标显示距离时继续显示与指引", (Action)CheckAstraxiomVisibility),
                Tuple.Create("挑战完成绿勾、地形排除和撤销", (Action)CheckChallengeMarks),
                Tuple.Create("独立存档、按地图合并、重开、撤销及版本拒绝", (Action)CheckProgress),
                Tuple.Create("旧自动完成逐项恢复、别名与保存失败", (Action)CheckSavedAutomaticRecovery),
                Tuple.Create("地图手动完成奇遇、旧隐藏点恢复、保存和撤销", (Action)CheckManualEncounterCompletion),
                Tuple.Create("奇遇与收集、手选与指引完成、共享快捷键和点位图片", (Action)CheckEncounterWorkspace),
                Tuple.Create("采集超时、跨会话丢弃及窗口切换", (Action)CheckCaptureQueue),
                Tuple.Create("主动选择功能前不采集小地图", (Action)CheckCaptureOptIn),
                Tuple.Create("打开奇遇和奇波时仅居中一次", (Action)CheckOpeningLocation),
                Tuple.Create("地区图鉴、精确刷新点及扫描状态", (Action)CheckChipoGuideData),
                Tuple.Create("完整奇波头像图集和地图标点绘制", (Action)CheckChipoPortraits),
                Tuple.Create("奇波子区的 Wiki 名单、筛选和地图指引", (Action)CheckChipoSubregions),
                Tuple.Create("图鉴与星结、收藏与刷新点的入口、共享路线和撤销", (Action)CheckChipoCaptureRoute),
                Tuple.Create("最近未完成、空中筛选和本机工具存档", (Action)CheckMapGuides),
                Tuple.Create("子区轮廓、实际进度分组与最近未完成指引", (Action)CheckEncounterAreas),
                Tuple.Create("账号读取、独立图鉴扫描入口与结果保存", (Action)CheckInformation),
                Tuple.Create("图鉴编号和奖励语境、点击坐标与扫描存档", (Action)CheckNativeCatalog),
                Tuple.Create("卡带末卡漏识别可补读，中途停滞仍保留有效图鉴", (Action)CheckCatalogTailRecovery),
                Tuple.Create("图鉴输入短暂遮挡、持续遮挡和主动停止", (Action)CheckAccountInputRetry),
                Tuple.Create("实时星结次数去重、会话隔离、存档与扫描校正", (Action)CheckLiveRewards),
                Tuple.Create("部分扫描逐物种校正、取消与多账号恢复", (Action)CatalogProgressRegression.Check),
                Tuple.Create("定向补扫仅更新漏项、核对账号并保留既有进度", (Action)CatalogProgressRegression.CheckSupplement),
                Tuple.Create("野外奖励提示的准确物种、奖励行和双帧确认", (Action)CheckFieldRewardNotice),
                Tuple.Create("双向最小化恢复、延迟确认与快速反转", (Action)CheckWindowPair),
                Tuple.Create("原生窗口框、停靠分区及无遮罩点位", (Action)CheckLayout),
                Tuple.Create("寻找功能显示地图和手动校准临时显示", (Action)CheckMapVisibility),
                Tuple.Create("内置数据缺失可恢复与离线底图", (Action)CheckBundledMapData),
                Tuple.Create("系统文字识别安装、跳过与重试界面", (Action)CheckRecognitionSetup)
            })
            {
                try { check.Item2(); result.AppendLine("通过  " + check.Item1); }
                catch (Exception ex) { failures++; result.AppendLine("失败  " + check.Item1 + "  " + ex.Message); }
            }
            File.WriteAllText(report, result.ToString(), new UTF8Encoding(true));
            return failures == 0 ? 0 : 1;
        }

        private static void CheckAccountInputRetry()
        {
            Task.Run(async () =>
            {
                int attempts = 0;
                await MainWindow.RetryAccountInput(() =>
                {
                    if (++attempts < 3) throw new AccountPointOccludedException();
                }, CancellationToken.None);
                Require(attempts == 3, "短暂遮挡消失后应只发送一次有效操作");
                attempts = 0;
                try
                {
                    await MainWindow.RetryAccountInput(() => { attempts++; throw new AccountPointOccludedException(); },
                        CancellationToken.None);
                    Require(false, "持续遮挡应停止");
                }
                catch (AccountPointOccludedException) { Require(attempts == 4, "等待次数必须有限"); }
                attempts = 0;
                using (var stop = new CancellationTokenSource())
                {
                    try
                    {
                        await MainWindow.RetryAccountInput(() =>
                        {
                            attempts++;
                            stop.Cancel();
                            throw new AccountPointOccludedException();
                        }, stop.Token);
                        Require(false, "等待期间应可停止");
                    }
                    catch (OperationCanceledException) { Require(attempts == 1, "取消后不得重发输入"); }
                }
                attempts = 0;
                try
                {
                    await MainWindow.RetryAccountInput(() => { attempts++; throw new InvalidOperationException("失去焦点"); },
                        CancellationToken.None);
                    Require(false, "失焦应立即停止");
                }
                catch (InvalidOperationException error) { Require(error.Message == "失去焦点" && attempts == 1, "普通错误不得重试"); }
            }).GetAwaiter().GetResult();
        }

        private static void CheckCatalogTailRecovery()
        {
            ChipoSpecies[] catalog = WikiClient.LoadChipoCatalog(CancellationToken.None);
            var confirmed = catalog.Where(entry => entry.Number != "107" && entry.Number != "200A")
                .ToDictionary(entry => entry.Id, entry => ScannerProgress.Create(entry, "undiscovered", null), StringComparer.Ordinal);
            int last = catalog.Length - 1;
            Require(catalog[last].Number == "200A" && catalog[last - 1].Number == "200" &&
                MainWindow.CanRetryCatalogTail(catalog, last - 1, confirmed) &&
                !MainWindow.CanRetryCatalogTail(catalog, last - 2, confirmed) &&
                !MainWindow.CanRetryCatalogTail(catalog, last, confirmed),
                "213 条已确认时只允许在倒数第二个编号停滞后进入末卡补读");
            confirmed.Remove(catalog[last - 1].Id);
            Require(!MainWindow.CanRetryCatalogTail(catalog, last - 1, confirmed),
                "未确认倒数第二张的读数时不能采用近末尾回退");
        }

        private static void CheckFieldRewardNotice()
        {
            ChipoSpecies[] catalog = WikiClient.LoadChipoCatalog(CancellationToken.None);
            ChipoSpecies species = catalog.First(entry => entry.RewardGoal == 5 &&
                catalog.Count(other => other.Name == entry.Name) == 1);
            var name = new ScreenText.RewardTextLine(species.Name, new RectangleF(200, 100, 80, 15));
            var far = new ScreenText.RewardTextLine(species.Name, new RectangleF(700, 100, 80, 15));
            var progress = new ScreenText.RewardTextLine("奇波星结进度 ２／５ ＋５０", new RectangleF(180, 123, 190, 16));
            var preview = new ScreenText.RewardTextLine("奇波星结进度 2/5", progress.Bounds);
            var adjacentBonus = new ScreenText.RewardTextLine("＋50", new RectangleF(373, 123, 40, 16));
            var remoteBonus = new ScreenText.RewardTextLine("＋50", new RectangleF(720, 123, 40, 16));
            var outOfRange = new ScreenText.RewardTextLine("奇波星结进度 6/5 +50", progress.Bounds);
            var failure = new ScreenText.RewardTextLine("星结失败", new RectangleF(220, 150, 100, 16));
            ChipoRewardNotice notice = ScreenText.ParseFieldReward(new[] { name, progress }, catalog);
            Require(notice != null && notice.Species == species && notice.Remaining == 3 &&
                ScreenText.ParseFieldReward(new[] { name, preview, adjacentBonus }, catalog).Remaining == 3 &&
                ScreenText.ParseFieldReward(new[] { name, preview, remoteBonus }, catalog) == null &&
                ScreenText.ParseFieldReward(new[] { far, progress }, catalog) == null &&
                ScreenText.ParseFieldReward(new[] { name }, catalog) == null &&
                ScreenText.ParseFieldReward(new[] { name, preview }, catalog) == null &&
                ScreenText.ParseFieldReward(new[] { name, outOfRange }, catalog) == null &&
                ScreenText.ParseFieldReward(new[] { name, progress, failure }, catalog) == null,
                "只有空间相邻的准确名称和明确到账进度可以确认");
            ChipoSpecies recordedSpecies = catalog.Single(entry => entry.Name == "雷灵仔");
            const string capturedProgress = "奇 波 星 结 进 度 4 ／ 5";
            ChipoRewardNotice recorded = ScreenText.ParseFieldRewardLayout(
                new[] { "Lv 23 雷 灵 仔" }, capturedProgress, "+ 50", catalog);
            Require(recorded != null && recorded.Species == recordedSpecies && recorded.Remaining == 1 &&
                ScreenText.ParseFieldRewardLayout(new[] { "Lv.23 雷仔" }, capturedProgress, "+50", catalog) == null &&
                ScreenText.ParseFieldRewardLayout(new[] { "Lv.23 雷灵仔" }, capturedProgress, "", catalog) == null &&
                ScreenText.ParseFieldRewardLayout(new[] { "Lv.23 雷灵仔" }, "", "+50", catalog) == null,
                "录像布局须拆读等级、精确物种、进度和到账奖励，缺项保持未确认");
            var next = new ChipoRewardNotice(species, 2);
            var different = new ChipoRewardNotice(recordedSpecies == species ?
                catalog.First(entry => entry.RewardGoal == 5 && entry != species) : recordedSpecies, 0);
            var gate = new ChipoRewardNoticeGate();
            Require(!gate.Observe(notice) && !gate.Observe(notice) &&
                !gate.Observe(null) && !gate.Observe(null, hasProgress: true) &&
                !gate.Observe(notice) && !gate.Observe(notice) &&
                !gate.Observe(null) && !gate.Observe(null) &&
                !gate.Observe(notice) && gate.Observe(notice) && !gate.Observe(notice) &&
                !gate.Observe(next) && gate.Observe(next) && !gate.Observe(next) &&
                !gate.Observe(notice) && !gate.Observe(notice) &&
                !gate.Observe(different) && gate.Observe(different) && !gate.Observe(different),
                "旧提示和单帧不得计数，连续显示两个不同的确切到账时可以立刻确认第二笔");
            ChipoRewardNotice completed = ScreenText.ParseFieldRewardLayout(
                new[] { "Lv 23 雷 灵 仔" }, "奇波星结进度5/5", "+ 50", catalog);
            Require(completed != null && completed.Remaining == 0 && completed.Species == recordedSpecies,
                "最后一次到账应解析为剩零次");
        }

        private static void CheckLiveRewards()
        {
            ChipoSpecies species = WikiClient.LoadChipoCatalog(CancellationToken.None).First(entry => entry.RewardGoal == 5);
            string folder = Path.Combine(Path.GetTempPath(), "starbond-live-rewards-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(folder, "map-tools.json"), scan = Path.Combine(folder, "scan.sqlite3");
            var state = new MapToolState(path);
            try
            {
                Guid session = state.BeginLiveRewardSession();
                Require(!state.TryRecordLiveReward(session, species, null) &&
                    !state.TryRecordLiveReward(session, species, -1) &&
                    !state.TryRecordLiveReward(session, species, 5) &&
                    !state.TryRecordLiveReward(Guid.Empty, species, 1),
                    "自动计数也必须拒绝未知次数、无扣减进度和无会话的结果");
                Require(state.TryRecordLiveReward(session, species, 3) &&
                    state.LiveRewardProgress(session, species).Remaining == 3 &&
                    !state.TryRecordLiveReward(session, species, 3) &&
                    !state.TryRecordLiveReward(session, species, 4),
                    "无扫描也可接收明确的倒计数，旧读数不得覆盖");
                var reopened = new MapToolState(path);
                reopened.Load();
                Require(reopened.LiveRewardProgress(session, species) == null,
                    "重开后不得把持久化的计数当成当前游戏账号的读数");
                state.SetCaught(species.Id, 2);
                Require(state.TryRecordLiveReward(session, species, 0) &&
                    state.LiveRewardProgress(session, species).Status == "completed" &&
                    state.Caught(species.Id) == 2, "已确认的绝对进度应校正漏读，同时保留手动记录");
                ScannerProgress.WriteNew(scan, new[] { species }, new Dictionary<string, ScannedChipo>
                    { { species.Id, ScannerProgress.Create(species, "remaining", 1) } });
                using (File.Open(path, FileMode.Open, FileAccess.Read, FileShare.Read))
                {
                    bool failed = false;
                    try { state.SetScannerPath(scan); }
                    catch (IOException) { failed = true; }
                    Require(failed && state.ScannerPath == null && state.LiveRewardProgress(session, species).Remaining == 0,
                        "扫描路径写入失败应保留实时进度");
                }
                state.SetScannerPath(scan);
                Require(state.LiveRewardProgress(session, species) == null &&
                    !state.TryRecordLiveReward(session, species, 0) &&
                    ScannerProgress.Read(state.ScannerPath, new[] { species })[species.Id].Remaining == 1,
                    "新扫描应以游戏读数为准，延迟回调不能影响结果");
                Guid fresh = state.BeginLiveRewardSession();
                Require(state.TryRecordLiveReward(fresh, species, 0), "扫描结束后应能开始新的自动计数会话");
                state.EndLiveRewardSession();
                string firstAccount = new string('A', 64), secondAccount = new string('B', 64);
                Guid otherAccount = state.BeginLiveRewardSession(firstAccount);
                Require(state.LiveRewardProgress(otherAccount, species) == null &&
                    !state.TryRecordLiveReward(fresh, species, 0) &&
                    state.TryRecordLiveReward(otherAccount, species, 4) &&
                    state.LiveRewardProgress(otherAccount, species).Remaining == 4,
                    "新的游戏会话不得继承旧账号的实时计数");
                var keyed = new MapToolState(path);
                keyed.Load();
                Require(keyed.HasUnverifiedLiveReward(species.Id) &&
                    keyed.LiveRewardProgress(keyed.BeginLiveRewardSession(secondAccount), species) == null &&
                    !keyed.HasUnverifiedLiveReward(species.Id), "确认另一个账号后不应透露上一账号的物种记录");
                Guid same = keyed.BeginLiveRewardSession(firstAccount);
                Require(same != otherAccount && keyed.LiveRewardProgress(same, species).Remaining == 4 &&
                    !keyed.HasUnverifiedLiveReward(species.Id) && !keyed.TryRecordLiveReward(otherAccount, species, 3),
                    "同账号重开应恢复存档，同时拒绝上一会话的延迟回调");
            }
            finally { if (Directory.Exists(folder)) Directory.Delete(folder, true); }
        }

        private static void CheckAutomaticAnchor()
        {
            var facility = new WikiPoint("worldmap_100.json:200128", "狼嚎平原·星脉节点", "star_node", new string[0],
                new PointF(3166.3172f, 6275.9263f), teleportLandingId: "world_borthpos.json:10050");
            var landing = new WikiPoint("world_borthpos.json:10050", "落点 10050", "teleport", new string[0],
                new PointF(3194.8098f, 6311.2104f));
            var unnamed = new WikiPoint("world_borthpos.json:10007", "落点 10007", "teleport", new string[0], new PointF(3208.8064f, 6247.8824f));
            PointF player = new PointF(3205, 6322);
            TeleportAnchor[] candidates = TeleportAnchor.Build(new[] { facility, landing, unnamed });
            TeleportAnchor found = TeleportAnchor.FindNear(candidates, player, 2.273);
            Require(found != null && found.Point == facility && found.Landing == landing.Location,
                "实际传送落点应显示对应设施的名称与落点坐标");
            Require(TeleportAnchor.FindNear(candidates, new PointF(3500, 7000), 2.273) == null,
                "当前位置远离落点时不得猜测锚点");
            var otherLanding = new WikiPoint("world_borthpos.json:101007", "落点 101007", "teleport", new string[0], player);
            Require(TeleportAnchor.FindNear(TeleportAnchor.Build(new[] { facility, landing, otherLanding }), player, 2.273) == null,
                "更近但没有名称的落点应阻止错误归给相邻锚点");
            var competitor = new WikiPoint("another", "野径", "teleport", new string[0], new PointF(3216, 6332));
            Require(TeleportAnchor.FindNear(TeleportAnchor.Build(new[] { facility, landing, competitor }), player, 2.273) == null,
                "两个相近的命名候选应保留为未确认");

            GrayRaster raster = TestRaster();
            PointF samplePosition = new PointF(320, 350);
            const double sampleScale = 2.273;
            var visualAnchor = new WikiPoint("test-waypoint", "测试星脉节点", "star_node", new string[0], new PointF(312, 345));
            MiniFrame sample = FromRaster(raster, samplePosition, sampleScale, 0, 1);
            var fix = new AbsoluteMatch(Similarity.At(sampleScale, 0, MiniFrame.Center, samplePosition), .98, .2);
            MethodInfo confirm = typeof(MainWindow).GetMethod("ConfirmAnchor", BindingFlags.Static | BindingFlags.NonPublic);
            var verified = (TeleportAnchor)confirm.Invoke(null, new object[] { sample, raster,
                TeleportAnchor.Build(new[] { visualAnchor }), fix, CancellationToken.None });
            Require(verified != null && verified.Point == visualAnchor, "应使用锚点附近底图确认真实小地图形状");
            MethodInfo search = typeof(MainWindow).GetMethod("FindAnchorFix", BindingFlags.Static | BindingFlags.NonPublic);
            var localized = (AbsoluteMatch)search.Invoke(null, new object[] { sample, raster,
                TeleportAnchor.Build(new[] { visualAnchor }), CancellationToken.None });
            Require(localized != null && Similarity.Distance(localized.Transform.Apply(MiniFrame.Center), samplePosition) < 7,
                "锚点搜索应能独立恢复角色位置");
        }

        private static void CheckMinimapScale()
        {
            const double miniScale = 2.273;
            const int dockedWidth = 556;
            double expected = AtlasView.FollowZoom(dockedWidth, 8192, miniScale);
            Require(Math.Abs(dockedWidth / expected - MiniFrame.Size * miniScale) < 1, "默认横向视野应与游戏小地图等宽");
            var map = new MapDefinition("width", "宽度", new Size(8192, 8192), null, null, null, 4, 8);
            FieldInfo zoom = typeof(AtlasView).GetField("zoom", BindingFlags.Instance | BindingFlags.NonPublic);
            using (var atlas = new AtlasView())
            {
                atlas.Size = new Size(dockedWidth, 1000);
                atlas.SetMap(map, CancellationToken.None);
                PointF position = new PointF(3200, 6300);
                atlas.Fix(position, 2.25, false);
                atlas.Fix(position, miniScale, true);
                Require(Math.Abs((double)zoom.GetValue(atlas) - expected) < .0001, "首次可靠定位应使用实拍测得的小地图比例");
                atlas.Width = 400;
                Require(Math.Abs((double)zoom.GetValue(atlas) - AtlasView.FollowZoom(400, map.Size.Width, miniScale)) < .0001,
                    "普通窗口缩窄后应保持默认地图跨度");
                atlas.Width = dockedWidth;
                atlas.SetExpanded(true);
                atlas.Width = 2400;
                Require(Math.Abs((double)zoom.GetValue(atlas) - expected) < .0001, "展开时应显示更广的地图范围");
                atlas.SetExpanded(false);
                atlas.Width = dockedWidth;
                Require(Math.Abs((double)zoom.GetValue(atlas) - expected) < .0001, "返回并排应恢复默认视野");
            }
        }

        private static void CheckReferencePoints()
        {
            var expected = new Dictionary<string, int[]>
            {
                { "tc-100000", new[] { 9, 66 } },
                { "tc-101000", new[] { 31, 9 } },
                { "tc-200000", new[] { 2, 8 } }
            };
            foreach (MapDefinition map in WikiClient.LoadCatalog(CancellationToken.None))
            {
                WikiPoint[] points = WikiClient.LoadPoints(map, CancellationToken.None);
                WikiPoint[] references = points.Where(point => point.IsReferencePoint).ToArray();
                Require(references.Count(point => point.Icon == WikiFeature.Reading) == expected[map.Id][0] &&
                    references.Count(point => point.Icon == WikiFeature.FixedChest) == expected[map.Id][1] &&
                    references.Select(point => point.Id).Distinct().Count() == references.Length,
                    map.Name + "应保留已核对的点位数量和唯一 ID");
                Require(references.All(point => point.Feature == WikiFeature.None && point.EncounterKind == point.Icon),
                    "书籍和宝箱应能手动跟踪，并避免进入仅识别小地图奇遇的流程");
            }

            MapDefinition valley = WikiClient.LoadCatalog(CancellationToken.None).First(map => map.Id == "tc-100000");
            WikiPoint[] valleyPoints = WikiClient.LoadPoints(valley, CancellationToken.None);
            WikiPoint book = valleyPoints.Single(point => point.Id == "worldmap_100.json:903211");
            WikiPoint chest = valleyPoints.Single(point => point.Id == "worldmap_100.json:400358");
            Require(valleyPoints.Single(point => point.Id == "worldmap_100.json:2610107").Icon == WikiFeature.FixedChest &&
                valleyPoints.Single(point => point.Id == "worldmap_100.json:2200025").Icon != WikiFeature.FixedChest,
                "应按核对过的 ID 纳入 Wiki 误分的金质宝箱，并排除未获确认的一般宝箱");
            using (var window = new MainWindow(Path.Combine(Path.GetTempPath(), "test-placeholder-unused.json")))
            {
                const BindingFlags instance = BindingFlags.Instance | BindingFlags.NonPublic;
                var atlas = (AtlasView)MainField("atlas").GetValue(window);
                var chests = (CheckBox)MainField("showFixedChests").GetValue(window);
                var selection = (Label)MainField("mapSelection").GetValue(window);
                MainField("currentMap").SetValue(window, valley);
                MainField("points").SetValue(window, new[] { book, chest });
                MainField("referencePoints").SetValue(window, new[] { book, chest });
                MainField("storeReady").SetValue(window, true);
                atlas.Size = new Size(600, 600);
                atlas.SetMap(valley, CancellationToken.None);
                atlas.Points = new[] { book, chest };
                atlas.ShowWikiPoints = true;
                Require(atlas.NearestPoint(book.Location) == null && atlas.NearestPoint(chest.Location) == null,
                    "Wiki 点位开关不应打开独立图层");
                atlas.ShowReading = true;
                Require(atlas.NearestPoint(book.Location) == book && atlas.NearestPoint(chest.Location) == null,
                    "仅阅读物可见时应只可选中书本");
                atlas.ShowReading = false;
                atlas.ShowFixedChests = true;
                atlas.Completed.Add(chest.Id);
                Require(atlas.NearestPoint(chest.Location) == chest && atlas.NearestPoint(book.Location) == null &&
                    atlas.NearestPoint(chest.Location, encounterOnly: true) == null && !atlas.IsCompleted(chest),
                    "固定宝箱应可选中，并与奇遇选点和完成状态隔离");

                typeof(MainWindow).GetMethod("SelectSection", instance).Invoke(window,
                    new[] { Enum.Parse(MainField("section").FieldType, "Map") });
                chests.Checked = true;
                typeof(MainWindow).GetMethod("PickMap", instance).Invoke(window, new object[] { chest.Location });
                Require(atlas.Selected == chest && selection.Text.Contains(chest.ToString()),
                    "在地图页选中箱子后应显示名称和坐标");
                chests.Checked = false;
                Require(atlas.Selected == null && selection.Text.Length == 0,
                    "关闭图层应同时清除标记选中状态和名称");

                typeof(MainWindow).GetMethod("SelectSection", instance).Invoke(window,
                    new[] { Enum.Parse(MainField("section").FieldType, "Encounter") });
                var encounterChests = (CheckBox)MainField("encounterFixedChests").GetValue(window);
                var encounterBooks = (CheckBox)MainField("encounterReading").GetValue(window);
                var targetLabel = (Label)MainField("atlasTarget").GetValue(window);
                Require(encounterChests is EncounterFilterTile && encounterBooks is EncounterFilterTile &&
                    encounterChests.Parent.Name == "encounterFilterTiles" && encounterBooks.Parent == encounterChests.Parent,
                    "宝箱与书籍应与乌咪使用同一行的筛选卡");
                encounterChests.Checked = true;
                encounterBooks.Checked = true;
                var at = chest.Location;
                atlas.SetHighlightedArea(new ExplorationArea(1, "宝箱测试子区", new[] {
                    new PointF(at.X - 20, at.Y - 20), new PointF(at.X + 20, at.Y - 20),
                    new PointF(at.X + 20, at.Y + 20), new PointF(at.X - 20, at.Y + 20)
                }), true);
                Require(chests.Checked && atlas.PointShown(chest) && !atlas.PointShown(book),
                    "两页应同步勾选，子区范围应限制可见参考点位");
                typeof(MainWindow).GetMethod("PickMap", instance).Invoke(window, new object[] { chest.Location });
                Require(atlas.Selected == chest && targetLabel.Text == chest.ToString() &&
                    (bool)MainField("mapCompletionSelection").GetValue(window),
                    "从寻找奇遇选中宝箱应显示位置并启用手动完成");
                MethodInfo toggleRegister = typeof(MainWindow).GetMethod("ToggleRegister", instance);
                toggleRegister.Invoke(window, null);
                Require(!atlas.PointShown(chest) && atlas.Selected == null,
                    "登记奇遇期间应暂时隐藏宝箱并清除原有选中状态");
                toggleRegister.Invoke(window, null);
                Require(encounterChests.Checked && atlas.PointShown(chest), "退出登记后应恢复已开启的宝箱图层");
                typeof(MainWindow).GetMethod("PickMap", instance).Invoke(window, new object[] { chest.Location });
                encounterChests.Checked = false;
                Require(!chests.Checked && atlas.Selected == null && targetLabel.Text != chest.ToString(),
                    "从寻找奇遇关闭图层也应清除选中状态");
                encounterChests.Checked = true;
                atlas.ManuallyCompleted.Add(chest.Id);
                MainField("waitingForEncounterArea").SetValue(window, false);
                typeof(MainWindow).GetMethod("ShowEncounterAreaProgress", instance).Invoke(window,
                    new object[] { new[] { book, chest } });
                Require(!atlas.PointShown(chest) && ((EncounterFilterTile)encounterChests).CountText == "1/1" &&
                    ((EncounterFilterTile)encounterBooks).CountText == "0/1", "两类卡片应独立显示完成数及总数");

                MethodInfo paint = typeof(AtlasView).GetMethod("PaintPin", instance);
                using (var picture = new Bitmap(80, 40))
                {
                    using (Graphics graphics = Graphics.FromImage(picture))
                    {
                        paint.Invoke(atlas, new object[] { graphics, WikiFeature.Reading, new PointF(20, 20), 28f });
                        paint.Invoke(atlas, new object[] { graphics, WikiFeature.FixedChest, new PointF(60, 20), 28f });
                    }
                    Color readingBadge = picture.GetPixel(20, 10), chestBadge = picture.GetPixel(60, 10);
                    Require(readingBadge.A == 255 && chestBadge.A == 255 && readingBadge != chestBadge,
                        "书本和箱子应绘制出颜色不同的实体图标");
                }
            }
        }

        private static void CheckPointIcons()
        {
            var keys = new string[0];
            var star = new WikiPoint("star", "狼嚎平原·星脉节点", "star_node", keys, new PointF(4000, 3900));
            var simple = new WikiPoint("simple", "灰石遗迹·简易节点", "teleport", keys, new PointF(4090, 3900));
            var portal = new WikiPoint("door", "夏露露村", "teleport", keys, new PointF(4000, 4100));
            var landing = new WikiPoint("world_borthpos.json:10060", "狼行野径", "teleport", keys, new PointF(4090, 4100));
            Require(star.Icon == WikiFeature.StarNode && simple.Icon == WikiFeature.SimpleNode && portal.Icon == WikiFeature.TeleportPortal,
                "星脉节点、简易节点、传送门应使用各自图案");
            Require(landing.Icon == WikiFeature.None, "仅记录出生与传送坐标的点位归入可选图层");

            var map = new MapDefinition("icons", "图标", new Size(8192, 8192), null, null, null, 4, 8);
            using (var atlas = new AtlasView())
            {
                atlas.Size = new Size(556, 700);
                atlas.SetMap(map, CancellationToken.None);
                atlas.Points = new[] { star, simple, portal, landing };
                atlas.Fix(new PointF(4000, 4000), 2.273, true);
                double zoom = AtlasView.FollowZoom(atlas.Width, map.Size.Width, 2.273);
                Require(atlas.NearestPoint(new PointF(star.Location.X + (float)(13 / zoom), star.Location.Y)) == star,
                    "放大图案后应可点击图案边缘");
                Require(atlas.NearestPoint(landing.Location) == null, "默认应隐藏普通落点");
                atlas.ShowWikiPoints = true;
                Require(atlas.NearestPoint(landing.Location) == landing, "开启 Wiki 点位后应可查看普通落点");
                atlas.ShowWikiPoints = false;
                atlas.SetAnchorMarker(landing);
                Require(atlas.NearestPoint(landing.Location) == landing, "当前落点作为锚点时应显示并可选中");

                var glyph = new Bitmap(12, 20);
                using (Graphics ink = Graphics.FromImage(glyph)) ink.FillRectangle(Brushes.DeepSkyBlue, 3, 0, 6, 20);
                var images = (Dictionary<WikiFeature, Bitmap>)typeof(AtlasView).GetField("featureIcons", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(atlas);
                images.Add(WikiFeature.StarNode, glyph);
                float size = (float)typeof(AtlasView).GetProperty("PinSize", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(atlas, null);
                MethodInfo paint = typeof(AtlasView).GetMethod("PaintPin", BindingFlags.Instance | BindingFlags.NonPublic);
                using (var picture = new Bitmap(80, 80))
                using (Graphics drawing = Graphics.FromImage(picture))
                {
                    Color ground = Color.FromArgb(65, 110, 40);
                    drawing.Clear(ground);
                    paint.Invoke(atlas, new object[] { drawing, WikiFeature.StarNode, new PointF(40, 40), size });
                    Require(size == 40 && picture.GetPixel(40, 22).ToArgb() == Color.DeepSkyBlue.ToArgb() &&
                        picture.GetPixel(58, 40).ToArgb() == ground.ToArgb(), "节点应保留原蓝色和透明边缘");
                }

                var arrival = new PointF(4033, 3908);
                atlas.SetAnchorMarker(star, arrival);
                atlas.Selected = new WikiPoint(star.Id, star.Name, star.Type, keys, arrival);
                Require(atlas.NearestPoint(star.Location) == star && atlas.NearestPoint(arrival) == null,
                    "已有节点可选中，关联落点不应出现第二个命中区域");
                MethodInfo project = typeof(AtlasView).GetMethod("ToDisplay", BindingFlags.Instance | BindingFlags.NonPublic);
                Point primary = Point.Round((PointF)project.Invoke(atlas, new object[] { star.Location }));
                Point duplicate = Point.Round((PointF)project.Invoke(atlas, new object[] { arrival }));
                using (var picture = new Bitmap(atlas.Width, atlas.Height))
                using (Graphics drawing = Graphics.FromImage(picture))
                {
                    Color ground = Color.FromArgb(65, 110, 40);
                    drawing.Clear(ground);
                    typeof(AtlasView).GetMethod("PaintMarkers", BindingFlags.Instance | BindingFlags.NonPublic)
                        .Invoke(atlas, new object[] { drawing, new RectangleF(3850, 3800, 400, 400) });
                    Require(picture.GetPixel(primary.X, primary.Y).ToArgb() == Color.DeepSkyBlue.ToArgb() &&
                        picture.GetPixel(duplicate.X, duplicate.Y).ToArgb() == ground.ToArgb(), "定位到已绘制的节点只应画一次");
                }
                atlas.Selected = null;
                atlas.CenterAt(new PointF(star.Location.X + (float)(atlas.Width / (2 * zoom)) + 12, arrival.Y));
                Require(atlas.NearestPoint(arrival) == star, "设施移出视野时应保留视野内的落点回退图钉");
                atlas.CenterAtPlayer();
                atlas.Points = new[] { simple, portal, landing };
                Require(atlas.NearestPoint(arrival) == star, "普通点位尚未载入时应提供一个锚点回退图案");
                atlas.Fix(arrival, 2.273, true);
                var shifted = (PointF)typeof(AtlasView).GetMethod("ActiveAnchorPosition", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(atlas, null);
                var hit = (PointF)typeof(AtlasView).GetMethod("WorldAt", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(atlas, new object[] { shifted });
                Require(atlas.NearestPoint(hit) == star && atlas.NearestPoint(arrival) == null, "图钉避让角色后应按绘制位置命中");
            }
        }

        private static void CheckSmoothFollow()
        {
            using (var atlas = new AtlasView())
            {
                var map = new MapDefinition("smooth", "测试地图", new Size(2048, 2048), null, null, null, 0, 0);
                atlas.Size = new Size(510, 700);
                atlas.SetMap(map, CancellationToken.None);
                atlas.CreateControl();
                var before = new PointF(920, 940);
                var next = new PointF(952, 964);
                atlas.Fix(before, 2.273, true);
                atlas.Fix(next, 2.273, true, true);
                const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
                FieldInfo shown = typeof(AtlasView).GetField("displayedPlayer", flags);
                Require(atlas.Player == next && (PointF)shown.GetValue(atlas) == before, "定位坐标应即时更新，画面从旧位置平滑过渡");
                long start = (long)typeof(AtlasView).GetField("motionStarted", flags).GetValue(atlas);
                typeof(AtlasView).GetMethod("AdvancePlayerMotion", flags).Invoke(atlas, new object[] { start + 55 });
                Require(Similarity.Distance((PointF)shown.GetValue(atlas), new PointF(936, 952)) < 1, "跟随应画出两次定位之间的位置");
                typeof(AtlasView).GetField("dragging", flags).SetValue(atlas, true);
                typeof(AtlasView).GetMethod("AdvancePlayerMotion", flags).Invoke(atlas, new object[] { start + 110 });
                typeof(AtlasView).GetMethod("OnMouseUp", flags).Invoke(atlas, new object[] { new MouseEventArgs(MouseButtons.Left, 1, 200, 200, 0) });
                Require((PointF)typeof(AtlasView).GetField("center", flags).GetValue(atlas) == next, "点击期间完成过渡，松开鼠标后应恢复居中跟随");
                var landing = new PointF(1700, 645);
                atlas.Fix(landing, 2.273, true);
                Require((PointF)shown.GetValue(atlas) == landing, "传送或重定位后的画面应直接跳到已验证的落点");

                atlas.PlayerHeading = Math.PI - .10;
                atlas.SetPlayerHeading(-Math.PI + .10, true);
                long turnStart = (long)typeof(AtlasView).GetField("headingStarted", flags).GetValue(atlas);
                MethodInfo advance = typeof(AtlasView).GetMethod("AdvancePlayerMotion", flags);
                FieldInfo shownHeading = typeof(AtlasView).GetField("displayedHeading", flags);
                advance.Invoke(atlas, new object[] { turnStart + 55 });
                Require(Math.Abs((double)shownHeading.GetValue(atlas) - Math.PI) < .02, "跨角度边界时应沿最短方向平滑转动");
                atlas.PlayerHeading = null;
                Require(shownHeading.GetValue(atlas) == null, "明确失效时应立即清除显示的旧朝向");

                MethodInfo pointsNearView = typeof(AtlasView).GetMethod("PointsNearView", flags);
                var near = new WikiPoint("near", "近点", "teleport", new string[0], new PointF(300, 300));
                var far = new WikiPoint("far", "远点", "teleport", new string[0], new PointF(1300, 1300));
                atlas.Points = new[] { near, far };
                var initial = (WikiPoint[])pointsNearView.Invoke(atlas, new object[] { new RectangleF(200, 200, 220, 220) });
                var following = (WikiPoint[])pointsNearView.Invoke(atlas, new object[] { new RectangleF(220, 210, 220, 220) });
                var panned = (WikiPoint[])pointsNearView.Invoke(atlas, new object[] { new RectangleF(1200, 1200, 220, 220) });
                Require(initial.SequenceEqual(new[] { near }) && ReferenceEquals(initial, following) &&
                    panned.SequenceEqual(new[] { far }), "微移视口应复用点位缓存，大幅平移时应读取新区域");
            }
        }

        private static void CheckPlayerHeading()
        {
            var shape = new[] { new PointF(12, 0), new PointF(-4, 6), new PointF(-1, 0), new PointF(-4, -6) };
            foreach (double direction in Enumerable.Range(0, 8).Select(index => index * Math.PI / 4).Concat(new[] { -.03 }))
            using (var picture = new Bitmap(MiniFrame.Size, MiniFrame.Size, System.Drawing.Imaging.PixelFormat.Format24bppRgb))
            {
                using (Graphics draw = Graphics.FromImage(picture))
                using (var gold = new SolidBrush(Color.FromArgb(244, 196, 95)))
                {
                    draw.Clear(Color.FromArgb(75, 120, 92));
                    Similarity rotate = Similarity.At(1, direction, PointF.Empty, MiniFrame.Center);
                    draw.FillPolygon(gold, shape.Select(rotate.Apply).ToArray());
                }
                double? angle = PlayerGlyph.Measure(Pixels.ReadBgr(picture));
                Require(angle.HasValue && Math.Abs(Math.IEEERemainder(angle.Value - direction, 2 * Math.PI)) < .14,
                    "原生图标的方向应跟随尖端");
            }
            Require(!PlayerGlyph.Measure(new byte[MiniFrame.Size * MiniFrame.Size * 3]).HasValue,
                "画面没有可识别图标时不得推定方向");
            using (var picture = new Bitmap(MiniFrame.Size, MiniFrame.Size, System.Drawing.Imaging.PixelFormat.Format24bppRgb))
            using (Graphics draw = Graphics.FromImage(picture))
            using (var gold = new SolidBrush(Color.FromArgb(244, 196, 95)))
            {
                draw.FillRectangle(gold, 86, 89, 17, 6);
                Require(!PlayerGlyph.Measure(Pixels.ReadBgr(picture)).HasValue, "对称金块没有可区分的箭尖");
                draw.Clear(Color.DarkSlateGray);
                draw.FillRectangle(gold, 86, 90, 14, 5);
                draw.FillRectangle(gold, 100, 92, 3, 1);
                Require(!PlayerGlyph.Measure(Pixels.ReadBgr(picture)).HasValue, "单像素凸起不得被当作箭尖");
            }

            var fit = Similarity.At(2, Math.PI / 2, MiniFrame.Center, new PointF(240, 350));
            Require(fit.MapHeading(0).HasValue && Math.Abs(fit.MapHeading(0).Value - Math.PI / 2) < .001 &&
                !fit.MapHeading(null).HasValue, "底图旋转应修正已知角度并保留未知状态");

            using (var atlas = new AtlasView())
            using (var picture = new Bitmap(64, 64))
            using (Graphics draw = Graphics.FromImage(picture))
            using (var edge = new Pen(Color.Black))
            {
                MethodInfo paint = typeof(AtlasView).GetMethod("PaintPlayer", BindingFlags.Instance | BindingFlags.NonPublic);
                object[] arguments = { draw, new PointF(32, 32), edge };
                atlas.Current = true;
                atlas.PlayerHeading = 0;
                paint.Invoke(atlas, arguments);
                Color arrowCenter = picture.GetPixel(32, 32);
                Require(picture.GetPixel(45, 32).A > 0 && picture.GetPixel(32, 19).A == 0 &&
                    arrowCenter.R > arrowCenter.G && arrowCenter.G > arrowCenter.B, "金色箭头应指向右方");
                draw.Clear(Color.Transparent);
                atlas.PlayerHeading = null;
                paint.Invoke(atlas, arguments);
                Require(picture.GetPixel(32, 32).A > 0 && picture.GetPixel(32, 19).A == 0, "朝向未知时显示圆点");
            }

            using (var window = new MainWindow(Path.Combine(Path.GetTempPath(), "starbond-heading-hold-test.json")))
            {
                var atlas = (AtlasView)MainField("atlas").GetValue(window);
                MethodInfo update = typeof(MainWindow).GetMethod("UpdateTrackedHeading", BindingFlags.Instance | BindingFlags.NonPublic);
                byte[] blank = new byte[MiniFrame.Size * MiniFrame.Size * 3];
                atlas.PlayerHeading = .5;
                MainField("lastHeadingTick").SetValue(window, 100L);
                update.Invoke(window, new object[] { new MiniFrame(blank, 280), Similarity.Identity, true });
                Require(atlas.PlayerHeading == .5, "位置可靠时短暂缺少朝向应保留箭头");
                update.Invoke(window, new object[] { new MiniFrame(blank, 461), Similarity.Identity, true });
                Require(!atlas.PlayerHeading.HasValue, "连续丢失朝向超过短暂保留时间后应显示圆点");
                atlas.PlayerHeading = .5;
                MainField("lastHeadingTick").SetValue(window, 500L);
                update.Invoke(window, new object[] { new MiniFrame(blank, 550), Similarity.Identity, false });
                Require(!atlas.PlayerHeading.HasValue, "重新定位时不可沿用上一处的朝向");
            }
        }

        private static void CheckMinimapCrop()
        {
            foreach (int height in new[] { 720, 1080, 1440 })
            {
                var client = new Rectangle(13, 31, height * 16 / 9, height);
                using (var picture = new Bitmap(client.Right, client.Bottom, System.Drawing.Imaging.PixelFormat.Format24bppRgb))
                using (Graphics draw = Graphics.FromImage(picture))
                using (var ring = new Pen(Color.GhostWhite, 2 * height / 1080f))
                {
                    draw.Clear(Color.FromArgb(60, 70, 80));
                    RectangleF prior = GameWindow.MinimapCrop(picture, client, false);
                    Require(GameWindow.MinimapCrop(picture, client, true) == prior, "没有亮环时应保留固定截取");
                    float scale = height / 1080f;
                    var center = new PointF(client.Left + 151 * scale, client.Top + 120 * scale);
                    float radius = 94.5f * scale;
                    draw.DrawArc(ring, center.X - radius, center.Y - radius, radius * 2, radius * 2, 0, 285);
                    Require(GameWindow.MinimapCrop(picture, client, true) == prior, "内圈无地形时不得采纳亮环");
                    draw.Clear(Color.FromArgb(60, 70, 80));
                    DrawMinimapTestTerrain(draw, center, scale);
                    draw.DrawArc(ring, center.X - radius, center.Y - radius, radius * 2, radius * 2, 0, 140);
                    Require(GameWindow.MinimapCrop(picture, client, true) == prior, "短亮弧不应被采纳为完整小地图");
                    draw.DrawArc(ring, center.X - radius, center.Y - radius, radius * 2, radius * 2, 0, 285);
                    RectangleF refined = GameWindow.MinimapCrop(picture, client, true);
                    var measured = new PointF(refined.Left + refined.Width / 2, refined.Top + refined.Height / 2);
                    Require(Similarity.Distance(measured, center) <= 1.5 * scale && Math.Abs(refined.Width / 2 - radius) <= 1.6 * scale,
                        "有三个象限亮环可见时应校正实际圆心和半径");
                    Require(GameWindow.MinimapCrop(picture, client, false) == prior, "加载画面应跳过圆环搜索");
                    var window = (GameWindow)Activator.CreateInstance(typeof(GameWindow), BindingFlags.Instance | BindingFlags.NonPublic,
                        null, new object[] { IntPtr.Zero, 0u }, null);
                    Require(AcceptMinimapCrop(window, picture, client, false) == prior && window.MinimapGeometry == 0,
                        "单帧亮环不得改变跟踪坐标系");
                    var queue = new CaptureQueue();
                    CaptureQueue.Request ignored = queue.Start(window.Identity, AppClock.Now + 5000);
                    int proposal;
                    Action accept;
                    window.PrepareMinimapCrop(picture, client, false, out proposal, out accept, ignored);
                    Require(proposal == 1 && !queue.Finish(ignored, ignored.Deadline + 1) && window.MinimapGeometry == 0,
                        "截图及时返回但匹配超时的帧不得提交新的截取");
                    ignored = queue.Start(window.Identity, AppClock.Now + 5000);
                    queue.Reset();
                    Require(window.PrepareMinimapCrop(picture, client, false, out proposal, out accept, ignored) == prior && proposal == 0,
                        "取消的截图不得确认新的截取");
                    RectangleF registered = AcceptMinimapCrop(window, picture, client, false);
                    Require(Math.Abs(registered.Width - refined.Width) < .01 && window.MinimapGeometry == 1,
                        "两帧一致后应固定经确认的截取");
                    draw.Clear(Color.Black);
                    Require(AcceptMinimapCrop(window, picture, client, false) == registered && window.MinimapGeometry == 1,
                        "短时遮挡不得改变已确认的截取");
                    var shifted = new PointF(client.Left + 143 * scale, client.Top + 124 * scale);
                    DrawMinimapTestTerrain(draw, shifted, scale);
                    draw.DrawArc(ring, shifted.X - radius, shifted.Y - radius, radius * 2, radius * 2, 0, 285);
                    Require(AcceptMinimapCrop(window, picture, client, false) == registered && window.MinimapGeometry == 1,
                        "同尺寸下单帧偏移仍保留已确认的截取");
                    RectangleF shiftedCrop = AcceptMinimapCrop(window, picture, client, false);
                    Require(shiftedCrop.Left < registered.Left && window.MinimapGeometry == 2,
                        "同尺寸下连续偏移应重新校正截取");
                    var resized = new Rectangle(client.Location, new Size(960, 540));
                    AcceptMinimapCrop(window, picture, resized, false);
                    Require(window.MinimapGeometry == 3, "换尺寸时应解除旧截取并使旧配准失效");

                    draw.Clear(Color.FromArgb(60, 70, 80));
                    DrawMinimapTestTerrain(draw, center, scale);
                    draw.DrawArc(ring, center.X - radius, center.Y - radius, radius * 2, radius * 2, 0, 285);
                    AcceptMinimapCrop(window, picture, client, false);
                    AcceptMinimapCrop(window, picture, client, false);
                    int beforeLoading = window.MinimapGeometry;
                    Require(AcceptMinimapCrop(window, picture, client, true) == prior && window.MinimapGeometry == beforeLoading + 1,
                        "传送时应解除旧截取以便同一窗口尺寸也能重新校正");
                    Require(AcceptMinimapCrop(window, picture, client, true) == prior && window.MinimapGeometry == beforeLoading + 1,
                        "连续加载帧不得重复改变截取坐标系");

                    draw.Clear(Color.FromArgb(60, 70, 80));
                    var largeHud = new PointF(client.Left + .170f * height, client.Top + .152f * height);
                    float largeRadius = .107f * height;
                    DrawMinimapTestTerrain(draw, largeHud, scale);
                    draw.DrawEllipse(ring, largeHud.X - largeRadius, largeHud.Y - largeRadius, largeRadius * 2, largeRadius * 2);
                    RectangleF largeCrop = GameWindow.MinimapCrop(picture, client, true);
                    Require(Similarity.Distance(new PointF(largeCrop.Left + largeCrop.Width / 2, largeCrop.Top + largeCrop.Height / 2),
                        largeHud) < 2 * scale && Math.Abs(largeCrop.Width / 2 - largeRadius) < 2 * scale,
                        "能够在第二种 HUD 布局中找回离先验较远的小地图");
                    var extent = new Rectangle(client.Location, new Size((int)Math.Ceiling(client.Width * .22), (int)Math.Ceiling(client.Height * .35)));
                    using (Bitmap partial = picture.Clone(extent, System.Drawing.Imaging.PixelFormat.Format24bppRgb))
                    {
                        RectangleF partialCrop = GameWindow.MinimapCrop(partial, new Rectangle(Point.Empty, client.Size), true);
                        partialCrop.Offset(client.X, client.Y);
                        Require(Math.Abs(partialCrop.Left - largeCrop.Left) < .1f && Math.Abs(partialCrop.Top - largeCrop.Top) < .1f &&
                            Math.Abs(partialCrop.Width - largeCrop.Width) < .1f, "局部屏幕截取应保持与整窗相同的地图坐标");
                    }
                }
            }
        }

        private static RectangleF AcceptMinimapCrop(GameWindow window, Bitmap picture, Rectangle client, bool loading)
        {
            int geometry;
            Action accept;
            RectangleF crop = window.PrepareMinimapCrop(picture, client, loading, out geometry, out accept);
            accept();
            return crop;
        }

        private static void DrawMinimapTestTerrain(Graphics draw, PointF center, float scale)
        {
            using (var road = new SolidBrush(Color.FromArgb(153, 151, 143)))
                for (int i = -6; i <= 6; i++)
                    draw.FillRectangle(road, center.X + i * 8 * scale, center.Y - 50 * scale, 4 * scale, 100 * scale);
        }

        private static void CheckCalibration()
        {
            PointF target = new PointF(1097, 625);
            Similarity original = Similarity.At(2.273, .22, MiniFrame.Center, target);
            PointF first = new PointF(47, 72), second = new PointF(113, 111), third = new PointF(60, 130);
            var size = new Size(2048, 2048);
            var points = new[] { new Landmark(first, original.Apply(first)), new Landmark(second, original.Apply(second)), new Landmark(third, original.Apply(third)) };
            Similarity fit;
            Require(Calibration.TryFit(points.Take(2).ToArray(), size, out fit) == null, "两个共同地标应完成校准");
            Require(Similarity.Distance(fit.Apply(MiniFrame.Center), target) < .05, "地标没有还原角色位置");
            Require(Calibration.TryFit(points, size, out fit) == null, "三个一致地标被拒绝");
            points[2] = new Landmark(third, new PointF(700, 1020));
            Require(Calibration.TryFit(points, size, out fit) != null, "不一致地标应被拒绝");
            points[1] = new Landmark(new PointF(48, 73), original.Apply(new PointF(48, 73)));
            Require(Calibration.TryFit(points.Take(2).ToArray(), size, out fit) != null, "间距不足应拒绝");
        }

        private static void CheckMotion()
        {
            GrayRaster reference = TestRaster();
            PointF center = new PointF(320, 350);
            const double scale = 2.273;
            MiniFrame first = FromRaster(reference, center, scale, 0, 1);
            AbsoluteMatch located = AbsoluteMatcher.Find(first, reference, null, 0, CancellationToken.None);
            Require(located != null && Similarity.Distance(located.Transform.Apply(MiniFrame.Center), center) < 7, "全局自动定位偏差超限");
            Similarity fit = Similarity.At(scale, 0, MiniFrame.Center, center);
            MiniFrame previous = first;
            int[] strides = { 4, 15, -8, -20, 3 };
            for (int i = 0; i < strides.Length; i++)
            {
                center = new PointF(center.X + (float)(strides[i] * scale), center.Y + (float)(2 * scale));
                MiniFrame frame = FromRaster(reference, center, scale, 0, (i + 2) * 360);
                Similarity? motion = FrameMatcher.Find(previous, frame);
                Require(motion.HasValue, "相邻帧变速或折返未匹配，步长 " + strides[i]);
                fit = fit.After(motion.Value);
                Require(Similarity.Distance(fit.Apply(MiniFrame.Center), center) < 3, "相邻帧位移方向或距离错误");
                previous = frame;
            }
            PointF remote = new PointF(730, 590);
            MiniFrame afterJump = FromRaster(reference, remote, scale, .43, 3600);
            Require(FrameMatcher.Find(previous, afterJump) == null, "视图大跳转应超出局部配准");
            AbsoluteMatch anchored = AbsoluteMatcher.Find(afterJump, reference, new PointF(751, 606), 100, CancellationToken.None);
            Require(anchored != null && Similarity.Distance(anchored.Transform.Apply(MiniFrame.Center), remote) < 7, "换向后的传送锚点附近自动重定位失败");
            AbsoluteMatch relocate = AbsoluteMatcher.Find(afterJump, reference, null, 0, CancellationToken.None);
            Require(relocate != null && Similarity.Distance(relocate.Transform.Apply(MiniFrame.Center), remote) < 7,
                "超出局部搜索后全图重定位失败" + (relocate == null ? "（无可信匹配）" : string.Format("（位置 {0}，匹配度 {1:0.000}）", relocate.Transform.Apply(MiniFrame.Center), relocate.Score)));
            Require(AbsoluteMatcher.Find(afterJump, reference, new PointF(320, 310), 70, CancellationToken.None) == null, "错误锚点不能给出可信位置");
            var blank = new MiniFrame(new byte[MiniFrame.Size * MiniFrame.Size * 3], 4100);
            Require(FrameMatcher.Find(afterJump, blank) == null && AbsoluteMatcher.Find(blank, reference, null, 0, CancellationToken.None) == null,
                "黑屏或失联画面应拒绝定位");
        }

        private static void CheckTerrainContrast()
        {
            GrayRaster luminance = TestRaster();
            byte[] pigments = luminance.Gray.Select(value => (byte)(128 + 4 * ((value - 128) / 6))).ToArray();
            var terrain = new GrayRaster(luminance.Width, luminance.Height, luminance.WorldPerPixel, pigments);
            var reference = new GrayRaster(luminance.Width, luminance.Height, luminance.WorldPerPixel, luminance.Gray, terrain);
            var center = new PointF(320, 350);
            const double scale = 2.273;
            MiniFrame ground = FromRaster(luminance, center, scale, 0, 1);
            MiniFrame backdrop = FromRaster(luminance, new PointF(725, 597), scale, .42, 1);
            var colors = new byte[ground.Bgr.Length];
            for (int p = 0, i = 0; p < ground.Gray.Length; p++, i += 3)
            {
                int tone = (44 * ground.Gray[p] + 56 * backdrop.Gray[p]) / 100;
                int contrast = (ground.Gray[p] - 128) / 6;
                colors[i] = (byte)(tone - contrast);
                colors[i + 1] = (byte)(tone - contrast / 3);
                colors[i + 2] = (byte)(tone + contrast);
            }
            var frame = new MiniFrame(colors, 1);
            Require(frame.Usable && AbsoluteMatcher.Find(frame, luminance, null, 0, CancellationToken.None) == null,
                "测试画面应有可用地形，同时无法通过单一灰度定位");
            foreach (var sample in new[] { frame, new MiniFrame(colors.Select(value => (byte)Math.Min(255, value + 25)).ToArray(), 2) })
            {
                AbsoluteMatch fix = AbsoluteMatcher.Find(sample, reference, null, 0, CancellationToken.None);
                Require(fix != null && Similarity.Distance(fix.Transform.Apply(MiniFrame.Center), center) < 7,
                    "地形色差应恢复受背景光影干扰的位置");
            }

            byte[] covered = (byte[])colors.Clone();
            const int radius = 12;
            foreach (Point icon in new[] { new Point(148, 96), new Point(85, 145) })
                for (int y = -radius; y <= radius; y++)
                    for (int x = -radius; x <= radius; x++)
                    {
                        if (x * x + y * y > radius * radius) continue;
                        int pixel = ((icon.Y + y) * MiniFrame.Size + icon.X + x) * 3;
                        covered[pixel] = 231;
                        covered[pixel + 1] = 174;
                        covered[pixel + 2] = 83;
                    }
            var withIcons = new MiniFrame(covered, 3);
            foreach (PointF? hint in new PointF?[] { new PointF(376, 303), null })
            {
                AbsoluteMatch localized = AbsoluteMatcher.Find(withIcons, reference, hint, 180, CancellationToken.None);
                Require(localized != null && Similarity.Distance(localized.Transform.Apply(MiniFrame.Center), center) < 7,
                    "半透明小地图有青蓝图标时，仍应能从附近或整图找回位置");
            }
        }

        private static void CheckOverviewTiles()
        {
            using (var mosaic = new Bitmap(512, 256))
            using (var first = new Bitmap(256, 256))
            using (var second = new Bitmap(256, 256))
            {
                mosaic.SetResolution(120, 120);
                first.SetResolution(96, 96);
                second.SetResolution(144, 144);
                using (Graphics left = Graphics.FromImage(first)) left.Clear(Color.Red);
                using (Graphics right = Graphics.FromImage(second)) right.Clear(Color.Blue);
                using (Graphics canvas = Graphics.FromImage(mosaic))
                {
                    WikiClient.DrawOverviewTile(canvas, first, 0, 0);
                    WikiClient.DrawOverviewTile(canvas, second, 1, 0);
                }
                Require(mosaic.GetPixel(255, 255).ToArgb() == Color.Red.ToArgb() &&
                    mosaic.GetPixel(256, 0).ToArgb() == Color.Blue.ToArgb() && mosaic.GetPixel(511, 255).ToArgb() == Color.Blue.ToArgb(),
                    "瓦片应按像素拼接，显示缩放不应造成拼缝和坐标偏移");
            }
        }

        private static void CheckIconObservation()
        {
            var at = new PointF(126, 123);
            MiniFrame blank = FromRaster(TestRaster(), new PointF(340, 390), 2.273, 0, 1);
            MiniFrame withIcon = WithIcon(blank, at, false);
            byte[] registered = IconTemplate.Register(withIcon, at);
            Require(registered != null, "可见图标应可登记");
            Require(IconTemplate.Register(WithIcon(blank, at, true), at) == null, "识别圆外的方形角落不能单独成为可登记图标");
            Presence shown = IconTemplate.Observe(withIcon, at, registered, 0), gone = IconTemplate.Observe(blank, at, registered, 0);
            Require(shown == Presence.Present && gone == Presence.Absent, "不能区分在场图标与背景");
            Presence outside = IconTemplate.Observe(blank, new PointF(90, 171), registered, 0);
            Require(outside == Presence.Unknown && IconTemplate.Observe(blank, at, registered, .3) == Presence.Unknown, "离开视野或旋转应为未知状态");
        }

        private static MiniFrame WithIcon(MiniFrame blank, PointF at, bool cornersOnly)
        {
            var color = (byte[])blank.Bgr.Clone();
            for (int dy = -6; dy <= 6; dy++)
                for (int dx = -6; dx <= 6; dx++)
                {
                    int i = (((int)at.Y + dy) * MiniFrame.Size + (int)at.X + dx) * 3;
                    int distance = dx * dx + dy * dy;
                    bool bright = cornersOnly ? distance > 36 : distance <= 24 && (Math.Abs(dx) <= 1 || Math.Abs(dy) <= 1);
                    color[i] = color[i + 1] = color[i + 2] = bright ? (byte)240 : (byte)19;
                }
            return new MiniFrame(color, 100);
        }

        private static void CheckAnchorBoundary()
        {
            GrayRaster original = TestRaster();
            var inside = new Point(324, 408);
            var outside = new Point(690, 601);
            var anchor = new PointF(516, 410);
            const int radius = 213;
            var duplicate = (byte[])original.Gray.Clone();
            const int halfPatch = 178;
            for (int y = -halfPatch; y <= halfPatch; y++)
                Array.Copy(original.Gray, (outside.Y + y) * original.Width + outside.X - halfPatch,
                    duplicate, (inside.Y + y) * original.Width + inside.X - halfPatch, halfPatch * 2 + 1);
            var raster = new GrayRaster(original.Width, original.Height, original.WorldPerPixel, duplicate);
            MiniFrame query = FromRaster(original, outside, 1.90, 0, 1000);
            AbsoluteMatch match = AbsoluteMatcher.Find(query, raster, anchor, radius, CancellationToken.None);
            Require(Similarity.Distance(outside, anchor) > radius && Math.Abs(outside.X - anchor.X) < radius && Math.Abs(outside.Y - anchor.Y) < radius,
                "夹具必须使竞争者位于粗略搜索矩形内、圆形范围外");
            Require(match != null && Similarity.Distance(match.Transform.Apply(MiniFrame.Center), inside) < 7, "圆外的重复图像挤掉了锚点圆内的匹配");
            anchor = new PointF(535, 408);
            match = AbsoluteMatcher.Find(query, raster, anchor, 211, CancellationToken.None);
            Require(match != null && Similarity.Distance(match.Transform.Apply(MiniFrame.Center), anchor) <= 211 &&
                Similarity.Distance(match.Transform.Apply(MiniFrame.Center), inside) < 7, "细化位置时丢失了锚点边缘的有效匹配");
        }

        private static void CheckRepeatedEncounter()
        {
            string directory = Path.Combine(Path.GetTempPath(), "starbond-encounter-test-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(directory, "progress.json");
            try
            {
                using (var window = new MainWindow(path))
                {
                    const string id = "tc-200000";
                    var point = new PointF(126, 123);
                    var center = new PointF(340, 390);
                    GrayRaster reference = TestRaster();
                    MiniFrame background = FromRaster(reference, center, 2.273, 0, 1);
                    MiniFrame visible = WithIcon(background, point, false);
                    Similarity fit = Similarity.At(2.273, 0, MiniFrame.Center, center);
                    var progress = (ProgressStore)MainField("progress").GetValue(window);
                    var encounter = new Encounter(id, "local-test", "测试图标", fit.Apply(point), fit.Angle, fit.Scale,
                        IconTemplate.Register(visible, point), EncounterStage.Registered);
                    progress.Put(encounter);
                    MainField("currentMap").SetValue(window, new MapDefinition(id, "测试地图", new Size(2048, 2048), null, null, null, 0, 0));
                    MainField("points").SetValue(window, new WikiPoint[0]);
                    MainField("raster").SetValue(window, new MapRaster(new Bitmap(2, 2), reference, 0));
                    MainField("catalogVerified").SetValue(window, true);
                    MainField("storeReady").SetValue(window, true);
                    MainField("tracking").SetValue(window, fit);
                    MainField("stable").SetValue(window, 3);
                    MainField("latest").SetValue(window, visible);
                    MainField("lastSuccessfulCapture").SetValue(window, 100L);
                    MainField("nextSearch").SetValue(window, long.MaxValue);
                    MethodInfo accept = typeof(MainWindow).GetMethod("AcceptFrame", BindingFlags.Instance | BindingFlags.NonPublic);
                    accept.Invoke(window, new object[] { new MiniFrame(visible.Bgr, 440), null });
                    var latest = new MiniFrame(background.Bgr, 800);
                    accept.Invoke(window, new object[] { latest, FrameMatcher.Find(visible, latest) });
                    for (long time = 1200; time <= 2400; time += 400)
                        accept.Invoke(window, new object[] { new MiniFrame(background.Bgr, time), null });
                    Require(progress.Records(id).Single().Stage == EncounterStage.Registered, "静止画面缺少图标时应保留登记");
                    accept.Invoke(window, new object[] { new MiniFrame(background.Bgr, 2800), null });
                    Require(progress.Records(id).Single().Stage == EncounterStage.Registered && !progress.Completed(id).Contains(encounter.Key),
                        "持续采到相同的缺失画面时应保留已登记的本机点位");
                }
            }
            finally { if (File.Exists(path)) File.Delete(path); if (Directory.Exists(directory)) Directory.Delete(directory); }
        }

        private static void CheckAutomaticEncounter()
        {
            string directory = Path.Combine(Path.GetTempPath(), "starbond-auto-test-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(directory, "progress.json");
            try
            {
                using (var window = new MainWindow(path))
                using (var icon = new Bitmap(15, 19))
                {
                    const string map = "tc-200000";
                    var pixel = new PointF(133, 119);
                    var center = new PointF(340, 390);
                    Similarity fit = Similarity.At(2.273, 0, MiniFrame.Center, center);
                    var point = new WikiPoint("puzzle-test", "解谜测试", "puzzle", new[] { "import-alias" }, fit.Apply(pixel));
                    var inner = new WikiPoint("inner", "靠近角色", "puzzle", new string[0], fit.Apply(new PointF(68, 92)));
                    var edge = new WikiPoint("edge", "靠近小地图边缘", "puzzle", new string[0], fit.Apply(new PointF(92, 21)));
                    var outside = new WikiPoint("outside", "小地图外", "puzzle", new string[0], fit.Apply(new PointF(176, 92)));
                    WikiPoint[] testPoints = { point, inner, edge, outside };
                    var progress = (ProgressStore)MainField("progress").GetValue(window);
                    var atlas = (AtlasView)MainField("atlas").GetValue(window);
                    var definition = new MapDefinition(map, "测试地图", new Size(2048, 2048), null, null, null, 0, 0);
                    MainField("currentMap").SetValue(window, definition);
                    MainField("points").SetValue(window, testPoints);
                    MainField("encounterPoints").SetValue(window, testPoints);
                    MainField("storeReady").SetValue(window, true);
                    MainField("tracking").SetValue(window, fit);
                    MainField("stable").SetValue(window, 3);
                    atlas.SetMap(definition, CancellationToken.None);
                    atlas.Points = testPoints;
                    atlas.CenterAt(point.Location);

                    using (Graphics drawing = Graphics.FromImage(icon))
                    {
                        drawing.FillEllipse(Brushes.White, 0, 7, 15, 12);
                        drawing.FillRectangle(Brushes.White, 1, 0, 4, 11);
                        drawing.FillRectangle(Brushes.White, 10, 0, 4, 11);
                    }
                    var glyph = new MinimapGlyph(icon, point.Feature);
                    ((Dictionary<WikiFeature, MinimapGlyph>)MainField("minimapGlyphs").GetValue(window)).Add(point.Feature, glyph);
                    MiniFrame background = FromRaster(TestRaster(), center, fit.Scale, fit.Angle, 1);
                    for (int y = -17; y <= 17; y++)
                        for (int x = -17; x <= 17; x++)
                        {
                            int index = (((int)pixel.Y + y) * MiniFrame.Size + (int)pixel.X + x) * 3;
                            background.Bgr[index] = 64;
                            background.Bgr[index + 1] = 96;
                            background.Bgr[index + 2] = 52;
                        }
                    byte[] before = (byte[])background.Bgr.Clone();
                    byte[] dimmed = (byte[])background.Bgr.Clone();
                    for (int y = -10; y <= 10; y++)
                        for (int x = -8; x <= 8; x++)
                        {
                            int index = (((int)pixel.Y + y) * MiniFrame.Size + (int)pixel.X + x) * 3;
                            bool covered = Math.Abs(x) <= 7 && Math.Abs(y) <= 9 && icon.GetPixel(x + 7, y + 9).A > 128;
                            before[index] = before[index + 1] = before[index + 2] = covered ? (byte)245 : (byte)35;
                            dimmed[index] = dimmed[index + 1] = dimmed[index + 2] = covered ? (byte)163 : (byte)35;
                        }
                    Require(glyph.Find(new MiniFrame(before, 1), pixel).HasValue, "已验证类别图形必须能从小地图采集");
                    Require(glyph.FindVisible(new MiniFrame(dimmed, 1), pixel).HasValue, "跟随视图应识别半透明的图案");
                    MethodInfo check = typeof(MainWindow).GetMethod("CheckEncounters", BindingFlags.Instance | BindingFlags.NonPublic);
                    Action<byte[], long> sample = (color, time) => check.Invoke(window, new object[] { new MiniFrame(color, time) });

                    for (int t = 100; t <= 2500; t += 400) sample(background.Bgr, t);
                    Require(atlas.NearestPoint(point.Location) == point && atlas.NearestPoint(inner.Location) == inner &&
                        atlas.NearestPoint(edge.Location) == edge && atlas.NearestPoint(outside.Location) == outside,
                        "图标缺失时，小地图内外的未完成地图点都应保持可选");
                    Require(!progress.Records(map).Any() && !File.Exists(path), "从未出现的图标不能创建完成或隐藏记录");

                    sample(before, 2700);
                    sample(before, 2900);
                    sample(before, 3100);
                    byte[] template = IconTemplate.Register(new MiniFrame(before, 3100), pixel);
                    Require(template != null, "测试图案应能登记");
                    var local = new Encounter(map, "local-puzzle-test", point.Name, point.Location, fit.Angle, fit.Scale,
                        template, EncounterStage.Registered);
                    progress.Put(local);
                    sample(before, 3200);
                    Encounter linked = progress.Records(map).Single();
                    Require(linked.Key == local.Key && linked.Location == local.Location && linked.WikiPointKey == point.Id,
                        "本机登记可关联到 Wiki 点位，同时应保留原坐标与记录键");
                    Similarity farther = Similarity.At(fit.Scale, fit.Angle, new PointF(158, 119), point.Location);
                    MainField("tracking").SetValue(window, farther);
                    for (int t = 3300; t <= 6500; t += 400) sample(background.Bgr, t);
                    Require(atlas.NearestPoint(point.Location) == point &&
                        progress.Records(map).Single().Stage == EncounterStage.Registered,
                        "已登记的图案离开普通判读范围后应保持未完成、可选");

                    MainField("tracking").SetValue(window, Similarity.At(fit.Scale, 0, MiniFrame.Center, new PointF(100, 100)));
                    sample(background.Bgr, 6700);
                    typeof(MainWindow).GetMethod("LoseFix", BindingFlags.Instance | BindingFlags.NonPublic)
                        .Invoke(window, new object[] { "测试重新定位" });
                    Require(atlas.NearestPoint(point.Location) == point, "离开小地图视野或定位中断后应保留点位");
                    var reopened = new ProgressStore(path);
                    reopened.Load();
                    Require(reopened.Completed(map).Count == 0 && reopened.HiddenOnMinimap(map).Count == 0,
                        "重开后不应出现由图案消失产生的完成或隐藏记录");
                }
            }
            finally { if (File.Exists(path)) File.Delete(path); if (Directory.Exists(directory)) Directory.Delete(directory); }
        }

        private static void CheckNearbyEncounterDisappearance()
        {
            string folder = Path.Combine(Path.GetTempPath(), "starbond-nearby-encounter-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(folder);
            try
            {
                const string map = "tc-100000";
                var definition = new MapDefinition(map, "测试地图", new Size(2048, 2048), null, null, null, 0, 0);
                var center = new PointF(340, 390);
                var innerPixel = new PointF(128, 101);
                var outerPixel = new PointF(143, 104);
                Similarity fit = Similarity.At(2.273, 0, MiniFrame.Center, center);
                GrayRaster terrain = TestRaster();
                MiniFrame ground = FromRaster(terrain, center, fit.Scale, fit.Angle, 1);
                MethodInfo check = typeof(MainWindow).GetMethod("CheckEncounters", BindingFlags.Instance | BindingFlags.NonPublic);
                MethodInfo undo = typeof(MainWindow).GetMethod("UndoLastAutomaticEncounter", BindingFlags.Instance | BindingFlags.NonPublic);
                foreach (WikiFeature feature in new[] { WikiFeature.ChipoPuzzle, WikiFeature.ExplorationChallenge, WikiFeature.Umi, WikiFeature.Astraxiom })
                {
                    string path = Path.Combine(folder, feature + ".json");
                    using (var window = new MainWindow(path))
                    using (Bitmap icon = WikiClient.LoadFeatureIcon(feature, CancellationToken.None))
                    {
                        bool astraxiom = feature == WikiFeature.Astraxiom;
                        PointF pixel = astraxiom ? innerPixel : outerPixel;
                        var point = new WikiPoint("near-test", "近距离测试", "nearby", new[] { "old-key" }, fit.Apply(pixel), feature, false);
                        WikiPoint[] points = { point };
                        var progress = (ProgressStore)MainField("progress").GetValue(window);
                        var atlas = (AtlasView)MainField("atlas").GetValue(window);
                        atlas.SetMap(definition, CancellationToken.None);
                        atlas.Points = points;
                        MainField("currentMap").SetValue(window, definition);
                        MainField("points").SetValue(window, points);
                        MainField("encounterPoints").SetValue(window, points);
                        MainField("storeReady").SetValue(window, true);
                        MainField("tracking").SetValue(window, fit);
                        MainField("stable").SetValue(window, 3);
                        var glyph = new MinimapGlyph(icon, feature);
                        ((Dictionary<WikiFeature, MinimapGlyph>)MainField("minimapGlyphs").GetValue(window)).Add(feature, glyph);
                        byte[] visible = RenderMinimapGlyph(ground, pixel, icon);
                        Require(glyph.FindVisible(new MiniFrame(visible, 1), pixel).HasValue, "应能识别近距离图案 · " + feature);
                        long tick = 100;
                        Action<byte[], int> sample = (color, count) =>
                        {
                            for (int i = 0; i < count; i++, tick += 400) check.Invoke(window, new object[] { new MiniFrame(color, tick) });
                        };

                        sample(visible, 2);
                        sample(ground.Bgr, 7);
                        Require(!progress.Completed(map).Any(), "只看见两帧不能记录完成 · " + feature);
                        sample(visible, 3);
                        sample(ground.Bgr, 3);
                        sample(visible, 1);
                        sample(ground.Bgr, 5);
                        Require(!progress.Completed(map).Any(), "短暂遮挡后应重新累计缺失证据 · " + feature);

                        PointF fartherPixel = astraxiom ? outerPixel : new PointF(160, 105);
                        Similarity farther = Similarity.At(fit.Scale, fit.Angle, fartherPixel, point.Location);
                        MainField("tracking").SetValue(window, farther);
                        if (astraxiom)
                        {
                            MiniFrame farGround = FromRaster(terrain, farther.Apply(MiniFrame.Center), fit.Scale, fit.Angle, 1);
                            sample(RenderMinimapGlyph(farGround, fartherPixel, icon), 3);
                            sample(farGround.Bgr, 6);
                            Require(!progress.Completed(map).Any(), "同在普通判读范围内，小圈外的星律消失也不能写入完成");
                        }
                        sample(ground.Bgr, 1);
                        MainField("tracking").SetValue(window, fit);
                        sample(ground.Bgr, 7);
                        Require(!progress.Completed(map).Any(), "离开可靠范围后以前的证据应失效 · " + feature);

                        if (feature == WikiFeature.Umi)
                        {
                            var sibling = new WikiPoint("other-site", "独立乌咪", "umi", new[] { point.Id },
                                new PointF(740, 750), feature, false);
                            atlas.Points = new[] { point, sibling };
                            MainField("points").SetValue(window, atlas.Points);
                            MainField("encounterPoints").SetValue(window, atlas.Points);
                            sample(visible, 3);
                            sample(ground.Bgr, 6);
                            Require(!progress.Completed(map).Any() && atlas.PointShown(sibling), "共享旧别名时不能误写另一个乌咪");
                            atlas.Points = points;
                            MainField("points").SetValue(window, points);
                            MainField("encounterPoints").SetValue(window, points);
                        }

                        sample(visible, 3);
                        Similarity underPlayer = Similarity.At(fit.Scale, fit.Angle, MiniFrame.Center, point.Location);
                        MainField("tracking").SetValue(window, underPlayer);
                        MainField("stable").SetValue(window, 0);
                        sample(ground.Bgr, 3);
                        Require(!progress.Completed(map).Any(), "玩家图标遮挡目标时不应完成 · " + feature);
                        PointF afterPixel = astraxiom ? new PointF(58, 101) : new PointF(42, 104);
                        Similarity afterApproach = Similarity.At(fit.Scale, fit.Angle, afterPixel, point.Location);
                        MainField("tracking").SetValue(window, afterApproach);
                        MainField("stable").SetValue(window, 3);
                        MiniFrame after = FromRaster(terrain, afterApproach.Apply(MiniFrame.Center), fit.Scale, fit.Angle, 1);
                        sample(after.Bgr, 6);
                        var reopened = new ProgressStore(path);
                        reopened.Load();
                        Require(reopened.Completed(map).Contains(point.Id) && !atlas.PointShown(point),
                            "近距离持续消失应记录已完成并隐藏对应点位 · " + feature);
                        undo.Invoke(window, null);
                        MainField("tracking").SetValue(window, fit);
                        sample(visible, 3);
                        sample(ground.Bgr, 7);
                        Require(!progress.Completed(map).Contains(point.Id) && atlas.PointShown(point),
                            "人工撤销后应保持未完成 · " + feature);
                    }
                }

                string localPath = Path.Combine(folder, "registered.json");
                using (var window = new MainWindow(localPath))
                {
                    PointF pixel = outerPixel;
                    var progress = (ProgressStore)MainField("progress").GetValue(window);
                    MiniFrame visible = WithIcon(ground, pixel, false);
                    var registered = new Encounter(map, "local-nearby-test", "本机登记", fit.Apply(pixel), fit.Angle, fit.Scale,
                        IconTemplate.Register(visible, pixel), EncounterStage.Registered);
                    progress.Put(registered);
                    MainField("currentMap").SetValue(window, definition);
                    MainField("storeReady").SetValue(window, true);
                    MainField("tracking").SetValue(window, fit);
                    MainField("stable").SetValue(window, 3);
                    for (long tick = 100; tick <= 3300; tick += 400)
                        check.Invoke(window, new object[] { new MiniFrame(tick < 1300 ? visible.Bgr : ground.Bgr, tick) });
                    Require(progress.Completed(map).Contains(registered.Key), "未绑定 Wiki 的本机登记点应恢复自动识别路径");
                }
            }
            finally { Directory.Delete(folder, true); }
        }

        private static byte[] RenderMinimapGlyph(MiniFrame ground, PointF pixel, Bitmap icon)
        {
            using (var scaled = new Bitmap(32, 32))
            {
                int width = (int)Math.Round(24.0 * icon.Width / Math.Max(icon.Width, icon.Height));
                int height = (int)Math.Round(24.0 * icon.Height / Math.Max(icon.Width, icon.Height));
                using (Graphics drawing = Graphics.FromImage(scaled))
                {
                    drawing.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBilinear;
                    drawing.DrawImage(icon, new Rectangle(16 - width / 2, 16 - height / 2, width, height));
                }
                byte[] rendered = (byte[])ground.Bgr.Clone();
                for (int y = 0; y < scaled.Height; y++)
                    for (int x = 0; x < scaled.Width; x++)
                    {
                        int at = (((int)pixel.Y + y - 16) * MiniFrame.Size + (int)pixel.X + x - 16) * 3;
                        rendered[at] = rendered[at + 1] = rendered[at + 2] = (byte)(37 + scaled.GetPixel(x, y).A * 208 / 255);
                    }
                return rendered;
            }
        }

        private static void CheckTrackingCadence()
        {
            string path = Path.Combine(Path.GetTempPath(), "starbond-cadence-" + Guid.NewGuid().ToString("N"), "progress.json");
            using (var window = new MainWindow(path))
            {
                var center = new PointF(340, 390);
                GrayRaster reference = TestRaster();
                MiniFrame origin = FromRaster(reference, center, 2.273, 0, 100);
                Similarity fit = Similarity.At(2.273, 0, MiniFrame.Center, center);
                MainField("currentMap").SetValue(window, new MapDefinition("tc-200000", "测试地图", new Size(2048, 2048), null, null, null, 0, 0));
                MainField("points").SetValue(window, new WikiPoint[0]);
                MainField("raster").SetValue(window, new MapRaster(new Bitmap(2, 2), reference, 0));
                MainField("catalogVerified").SetValue(window, true);
                MainField("nextSearch").SetValue(window, long.MaxValue);
                MethodInfo accept = typeof(MainWindow).GetMethod("AcceptFrame", BindingFlags.Instance | BindingFlags.NonPublic);
                accept.Invoke(window, new object[] { origin, null });
                MainField("tracking").SetValue(window, fit);
                MainField("stable").SetValue(window, 3);
                MainField("lastReliableFrame").SetValue(window, origin.Tick);

                MiniFrame unclear = FromRaster(reference, new PointF(670, 680), 2.273, 0, 240);
                accept.Invoke(window, new object[] { unclear, null });
                Require((bool)MainField("missedMotion").GetValue(window) && MainField("latest").GetValue(window) == origin &&
                    (int)MainField("stable").GetValue(window) == 0, "单次失配应保留上次可靠画面，并暂停连续完成核对");

                byte[] recovered = (byte[])origin.Bgr.Clone();
                recovered[0] = (byte)(origin.Bgr[0] ^ 1);
                accept.Invoke(window, new object[] { new MiniFrame(recovered, 380), Similarity.Identity });
                Require(!(bool)MainField("missedMotion").GetValue(window), "下一帧匹配成功应立即恢复跟随");
                for (int frame = 1; frame <= 80; frame++)
                {
                    byte[] sample = (byte[])origin.Bgr.Clone();
                    sample[0] = (byte)(origin.Bgr[0] ^ (frame + 1));
                    long tick = 380 + 140L * frame;
                    accept.Invoke(window, new object[] { new MiniFrame(sample, tick), Similarity.Identity });
                    if (frame == 1 || frame == 2)
                        Require((long)MainField("lastEncounterScan").GetValue(window) == (frame == 1 ? 380 : tick), "快速跟踪时标点扫描应独立计时");
                    if (frame == 5 || frame == 6)
                        Require((int)MainField("stable").GetValue(window) == (frame == 5 ? 0 : 3), "提速应保留按时间判断的定位稳定条件");
                }
                var rebased = (Similarity?)typeof(MainWindow).GetMethod("Rebase", BindingFlags.Instance | BindingFlags.NonPublic)
                    .Invoke(window, new object[] { origin, fit });
                Require(rebased.HasValue, "更高帧率下应保留约十二秒的历史供绝对配准追赶");

                var stopped = (MiniFrame)MainField("latest").GetValue(window);
                var preview = (MiniMapView)MainField("mini").GetValue(window);
                preview.SetFrame(null);
                accept.Invoke(window, new object[] { new MiniFrame(stopped.Bgr, stopped.Tick + 140), null });
                Require(typeof(MiniMapView).GetField("frame", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(preview) == stopped,
                    "相同画面再次采集后应能恢复清空的预览");
                for (int frame = 2; frame <= 90; frame++)
                    accept.Invoke(window, new object[] { new MiniFrame(stopped.Bgr, stopped.Tick + 140L * frame), null });
                byte[] moved = (byte[])stopped.Bgr.Clone();
                moved[0] ^= 1;
                accept.Invoke(window, new object[] { new MiniFrame(moved, stopped.Tick + 140L * 91), Similarity.Identity });
                rebased = (Similarity?)typeof(MainWindow).GetMethod("Rebase", BindingFlags.Instance | BindingFlags.NonPublic)
                    .Invoke(window, new object[] { stopped, fit });
                Require(rebased.HasValue, "静止期间多次采到的相同画面仍应作为最近的配准基准");

                var atlas = (AtlasView)MainField("atlas").GetValue(window);
                atlas.PlayerHeading = 0;
                long afterGap = stopped.Tick + 140L * 91 + 1500;
                accept.Invoke(window, new object[] { new MiniFrame(moved, afterGap), null });
                Require(!atlas.PlayerHeading.HasValue, "采集间隔过长时相同画面也不能继续显示旧朝向");
                atlas.PlayerHeading = 0;
                var recropped = new MiniFrame(moved, afterGap + 140, false, 1);
                accept.Invoke(window, new object[] { recropped, Similarity.Identity });
                rebased = (Similarity?)typeof(MainWindow).GetMethod("Rebase", BindingFlags.Instance | BindingFlags.NonPublic)
                    .Invoke(window, new object[] { stopped, fit });
                Require(MainField("latest").GetValue(window) == recropped && MainField("tracking").GetValue(window) == null &&
                    !atlas.Current && !atlas.PlayerHeading.HasValue && !rebased.HasValue,
                    "截取坐标变化时应丢弃旧变换和朝向，即使画面哈希相同");
            }
        }

        private static void CheckNearbyReacquisition()
        {
            string path = Path.Combine(Path.GetTempPath(), "starbond-nearby-" + Guid.NewGuid().ToString("N"), "progress.json");
            using (var window = new MainWindow(path))
            {
                GrayRaster reference = TestRaster();
                var map = new MapDefinition("tc-200000", "测试地图", new Size(2048, 2048), null, null, null, 0, 0);
                var previous = new PointF(305, 350);
                var current = new Point(340, 390);
                var duplicate = new Point(744, 614);
                var gray = (byte[])reference.Gray.Clone();
                const int half = 182;
                for (int y = -half; y <= half; y++)
                    Array.Copy(reference.Gray, (current.Y + y) * reference.Width + current.X - half,
                        gray, (duplicate.Y + y) * reference.Width + duplicate.X - half, half * 2 + 1);
                reference = new GrayRaster(reference.Width, reference.Height, reference.WorldPerPixel, gray);
                MiniFrame frame = FromRaster(reference, current, 2.273, 0, AppClock.Now - 4000);
                Require(AbsoluteMatcher.Find(frame, reference, null, 0, CancellationToken.None) == null,
                    "测试地图两处相同地形应在全图搜索中产生歧义");
                const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
                var accept = typeof(MainWindow).GetMethod("AcceptFrame", flags);
                accept.Invoke(window, new object[] { frame, null });
                long now = AppClock.Now;
                MainField("currentMap").SetValue(window, map);
                MainField("points").SetValue(window, new WikiPoint[0]);
                MainField("raster").SetValue(window, new MapRaster(new Bitmap(2, 2), reference, 0));
                MainField("catalogVerified").SetValue(window, true);
                MainField("lastReliableFrame").SetValue(window, now - 3000);
                ((Dictionary<string, PointF>)MainField("lastLocations").GetValue(window))[map.Id] = previous;
                MainField("nextRegionSearch").SetValue(window, long.MaxValue);
                MethodInfo nearby = typeof(MainWindow).GetMethod("RecentLocation", flags);
                Require(nearby.Invoke(window, new object[] { now + 10000 }) == null, "过时的位置应让位给底图搜索");
                accept.Invoke(window, new object[] { new MiniFrame(frame.Bgr, now), null });
                typeof(MainWindow).GetMethod("TryAutomatic", flags).Invoke(window, null);
                WaitForMapSearch(window, accept, frame);
                var fit = (Similarity?)MainField("tracking").GetValue(window);
                Require(fit.HasValue && Similarity.Distance(fit.Value.Apply(MiniFrame.Center), current) < 7,
                    "间隔三秒时应在上次位置附近恢复定位");

                using (var request = new CancellationTokenSource())
                {
                    MainField("tracking").SetValue(window, null);
                    MainField("search").SetValue(window, request);
                    MainField("lastReliableFrame").SetValue(window, AppClock.Now);
                    ((Dictionary<string, PointF>)MainField("lastLocations").GetValue(window))[map.Id] = previous;
                    var wide = new TaskCompletionSource<AbsoluteMatch>();
                    MiniFrame earlier = new MiniFrame(new byte[frame.Bgr.Length], AppClock.Now);
                    MethodInfo retry = typeof(MainWindow).GetMethod("RetryNearbyWhileWideSearch", flags);
                    var pending = (Task<Tuple<MiniFrame, AbsoluteMatch>>)retry.Invoke(window,
                        new object[] { earlier, reference, wide.Task, request });
                    long deadline = AppClock.Now + 3500;
                    while (!pending.IsCompleted && AppClock.Now < deadline)
                    {
                        accept.Invoke(window, new object[] { new MiniFrame(frame.Bgr, AppClock.Now), null });
                        Application.DoEvents();
                        Thread.Sleep(15);
                    }
                    MainField("search").SetValue(window, null);
                    request.Cancel();
                    Require(pending.Status == TaskStatus.RanToCompletion && pending.Result != null && !wide.Task.IsCompleted &&
                        Similarity.Distance(pending.Result.Item2.Transform.Apply(MiniFrame.Center), current) < 7,
                        "全图搜索未结束时应凭新的可信画面恢复附近定位");
                }
            }
        }

        private static void CheckLoadingScreen()
        {
            using (var picture = new Bitmap(720, 420))
            using (Graphics graphics = Graphics.FromImage(picture))
            using (var pale = new SolidBrush(Color.FromArgb(241, 238, 233)))
            using (var dimPale = new SolidBrush(Color.FromArgb(217, 214, 209)))
            {
                var client = new Rectangle(33, 23, 640, 360);
                graphics.Clear(Color.White);
                Require(!GameWindow.IsLoadingScreen(picture, client), "全白画面缺少加载提示栏边界");
                graphics.Clear(Color.DarkSlateGray);
                graphics.FillRectangle(pale, client.Left + client.Width / 3, client.Top + client.Height * 3 / 4, client.Width / 3, client.Height / 4);
                Require(!GameWindow.IsLoadingScreen(picture, client), "局部浅色物体不应触发加载识别");
                graphics.Clear(Color.DarkSlateGray);
                graphics.FillRectangle(pale, client.Left, client.Top + client.Height * 77 / 100, client.Width, 1);
                graphics.FillRectangle(pale, client.Left, client.Top + client.Height * 97 / 100, client.Width, 1);
                Require(!GameWindow.IsLoadingScreen(picture, client), "孤立的横线不应触发加载识别");
                graphics.FillRectangle(pale, client.Left, client.Top + client.Height * 3 / 4, client.Width, client.Height / 4);
                graphics.FillRectangle(Brushes.DarkGray, client.Left + 299, client.Top + 342, 42, 12);
                Require(GameWindow.IsLoadingScreen(picture, client), "应识别带浅色提示栏和局部装饰的加载页");
                graphics.FillRectangle(dimPale, client.Left, client.Top + client.Height * 3 / 4, client.Width, client.Height / 4);
                Require(GameWindow.IsLoadingScreen(picture, client), "加载提示栏稍暗时应继续识别");
            }

            string path = Path.Combine(Path.GetTempPath(), "starbond-loading-" + Guid.NewGuid().ToString("N"), "progress.json");
            using (var window = new MainWindow(path))
            using (var oldSearch = new CancellationTokenSource())
            {
                var map = new MapDefinition("tc-200000", "测试地图", new Size(2048, 2048), null, null, null, 0, 0);
                MainField("currentMap").SetValue(window, map);
                const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
                MethodInfo accept = typeof(MainWindow).GetMethod("AcceptFrame", flags);
                MethodInfo useFix = typeof(MainWindow).GetMethod("UseFix", flags);
                GrayRaster reference = TestRaster();
                var before = new PointF(340, 390);
                MiniFrame first = FromRaster(reference, before, 2.273, 0, 1000);
                var atlas = (AtlasView)MainField("atlas").GetValue(window);
                accept.Invoke(window, new object[] { first, null });
                useFix.Invoke(window, new object[] { Similarity.At(2.273, 0, MiniFrame.Center, before), false });
                MainField("tracking").SetValue(window, null);
                MainField("search").SetValue(window, oldSearch);
                var loading = new MiniFrame(first.Bgr, 1140, true);
                accept.Invoke(window, new object[] { loading, null });
                Require(first.Usable && !loading.Usable && oldSearch.IsCancellationRequested && atlas.Player == before && !atlas.Current,
                    "加载页需在相同小地图哈希早退前处理，并取消搜索、保留可靠位置");
                Require((long)MainField("lastReliableFrame").GetValue(window) == 0 && MainField("latest").GetValue(window) == null,
                    "过场中旧帧和旧坐标不能作为新的匹配参考");
                accept.Invoke(window, new object[] { new MiniFrame(new byte[first.Bgr.Length], 1280), null });
                Require(MainField("latest").GetValue(window) == null, "加载页消失后的黑屏仍应等待小地图");
                typeof(MainWindow).GetMethod("ResetFrames", flags).Invoke(window, new object[] { "读取中断" });
                Require((bool)MainField("sceneChangePending").GetValue(window), "当前游戏窗口的采集中断应保留过场状态");
                MainField("points").SetValue(window, new WikiPoint[0]);
                MainField("raster").SetValue(window, new MapRaster(new Bitmap(2, 2), reference, 0));
                MainField("catalogVerified").SetValue(window, true);
                ((CheckBox)MainField("autoRegion").GetValue(window)).Checked = false;
                var destination = new PointF(735, 598);
                MiniFrame arrived = FromRaster(reference, destination, 2.273, .37, AppClock.Now);
                accept.Invoke(window, new object[] { arrived, null });
                Require(ReferenceEquals(MainField("latest").GetValue(window), arrived) && (bool)MainField("sceneChangePending").GetValue(window),
                    "加载后的第一张清晰画面应进入重定位流程");
                WaitForMapSearch(window, accept, arrived);
                Require(atlas.Current && atlas.Player.HasValue && Similarity.Distance(atlas.Player.Value, destination) < 7 &&
                    !(bool)MainField("sceneChangePending").GetValue(window),
                    "确认新位置后应立即结束过场状态");
            }
        }

        private static void WaitForMapSearch(MainWindow window, MethodInfo accept, MiniFrame frame)
        {
            long deadline = AppClock.Now + 6000;
            long nextFrame = AppClock.Now + 140;
            while (MainField("search").GetValue(window) != null && AppClock.Now < deadline)
            {
                long now = AppClock.Now;
                if (now >= nextFrame)
                {
                    accept.Invoke(window, new object[] { new MiniFrame(frame.Bgr, now), null });
                    nextFrame = now + 140;
                }
                Application.DoEvents();
                Thread.Sleep(10);
            }
        }

        private static void CheckAstraxiomVisibility()
        {
            string folder = Path.Combine(Path.GetTempPath(), "starbond-astraxiom-test-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(folder, "progress.json");
            try
            {
                using (var window = new MainWindow(path))
                using (var icon = new Bitmap(19, 19))
                {
                    const string mapId = "tc-100000";
                    var pixel = new PointF(121, 105);
                    var center = new PointF(340, 390);
                    Similarity fit = Similarity.At(2.273, 0, MiniFrame.Center, center);
                    var map = new MapDefinition(mapId, "测试地图", new Size(2048, 2048), null, null, null, 0, 0);
                    var star = new WikiPoint("astral-test", "测试星律", "astraxiom", new[] { "astral-test", "legacy-astral-id" }, fit.Apply(pixel));
                    var puzzle = new WikiPoint("nearby-puzzle", "附近解谜", "puzzle", new string[0], fit.Apply(new PointF(50, 105)));
                    var atlas = (AtlasView)MainField("atlas").GetValue(window);
                    var progress = (ProgressStore)MainField("progress").GetValue(window);
                    GrayRaster terrain = TestRaster();
                    MiniFrame ground = FromRaster(terrain, center, fit.Scale, fit.Angle, 1);
                    MiniFrame present = WithIcon(ground, pixel, false);
                    var record = new Encounter(mapId, "local-astral-test", "测试星律", star.Location, fit.Angle, fit.Scale,
                        IconTemplate.Register(present, pixel), EncounterStage.Registered, star.Id);
                    progress.RememberMinimapVisibility(mapId, new[] { star.Id, puzzle.Id }, new string[0]);
                    progress.Put(record);
                    var reopened = new ProgressStore(path);
                    reopened.Load();
                    Require(reopened.HiddenOnMinimap(mapId).SetEquals(new[] { star.Id, puzzle.Id }),
                        "测试存档应包含星律与普通奇遇的旧隐藏状态");
                    atlas.SetMap(map, CancellationToken.None);
                    atlas.Points = new[] { star, puzzle };
                    Require(atlas.PointShown(star), "旧暂隐藏记录应允许星律重新显示和指引");
                    MainField("points").SetValue(window, atlas.Points);
                    atlas.CenterAt(star.Location);
                    MainField("currentMap").SetValue(window, map);
                    MainField("encounterPoints").SetValue(window, new[] { star, puzzle });
                    MainField("storeReady").SetValue(window, true);
                    MainField("tracking").SetValue(window, fit);
                    MainField("stable").SetValue(window, 3);
                    using (Graphics graphics = Graphics.FromImage(icon))
                        graphics.FillEllipse(Brushes.White, 3, 5, 13, 9);
                    var glyphs = (Dictionary<WikiFeature, MinimapGlyph>)MainField("minimapGlyphs").GetValue(window);
                    MethodInfo check = typeof(MainWindow).GetMethod("CheckEncounters", BindingFlags.Instance | BindingFlags.NonPublic);
                    for (long tick = 400; tick <= 1200; tick += 400)
                        check.Invoke(window, new object[] { new MiniFrame(present.Bgr, tick) });
                    glyphs.Add(WikiFeature.Astraxiom, new MinimapGlyph(icon, WikiFeature.Astraxiom));
                    var fartherPixel = new PointF(136, 119);
                    Similarity farther = Similarity.At(fit.Scale, fit.Angle, fartherPixel, star.Location);
                    Require(IconTemplate.InView(fartherPixel) && MiniFrame.Inside(fartherPixel, MinimapGlyph.VisibleRadius),
                        "模拟离开星律的近距离显示圈，但仍处于通用小地图判读范围");
                    MainField("tracking").SetValue(window, farther);
                    MiniFrame outsideDisplay = FromRaster(terrain, farther.Apply(MiniFrame.Center), farther.Scale, farther.Angle, 1);
                    for (long tick = 1600; tick <= 4800; tick += 400)
                        check.Invoke(window, new object[] { new MiniFrame(outsideDisplay.Bgr, tick) });
                    var beyondMinimap = new PointF(171, 170);
                    Similarity beyond = Similarity.At(fit.Scale, fit.Angle, beyondMinimap, star.Location);
                    MainField("tracking").SetValue(window, beyond);
                    MiniFrame beyondFrame = FromRaster(terrain, beyond.Apply(MiniFrame.Center), beyond.Scale, beyond.Angle, 5200);
                    check.Invoke(window, new object[] { beyondFrame });
                    Require(progress.Records(mapId).Single().Stage == EncounterStage.Registered &&
                        atlas.PointShown(star) && atlas.PointShown(puzzle) && atlas.NearestPoint(star.Location) == star,
                        "星律和同屏普通奇遇离开显示范围后仍应可见，星律也可选");

                    const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
                    Type main = typeof(MainWindow);
                    long now = AppClock.Now;
                    MainField("latest").SetValue(window, new MiniFrame(ground.Bgr, now));
                    MainField("lastSuccessfulCapture").SetValue(window, now);
                    atlas.Fix(star.Location, fit.Scale, true);
                    main.GetMethod("SelectSection", flags).Invoke(window, new[] { Enum.Parse(main.GetNestedType("Section", BindingFlags.NonPublic), "Encounter") });
                    var filters = (EncounterFilterTile[])MainField("encounterKinds").GetValue(window);
                    EncounterFilterTile stars = filters.Single(tile => (WikiFeature)tile.Tag == WikiFeature.Astraxiom);
                    stars.Checked = true;
                    var guide = typeof(AtlasView).GetField("guideTarget", flags);
                    Require(guide.GetValue(atlas) == star, "本图无子区限制时应指引最近的未完成星律");
                    atlas.ShowWikiPoints = true;
                    stars.Checked = false;
                    Require(!atlas.PointShown(star) && guide.GetValue(atlas) != star && atlas.PointShown(puzzle),
                        "关闭星律分类只应影响该分类的地图显示与指引");
                    stars.Checked = true;
                    var area = new ExplorationArea(1, "测试子区",
                        new[] { new PointF(0, 0), new PointF(800, 0), new PointF(800, 800), new PointF(0, 800) });
                    atlas.SetHighlightedArea(area, true);
                    Require(!atlas.PointShown(star), "当前子区应排除无此子区标识的星律");
                    atlas.SetHighlightedArea(null, false);
                    Require(atlas.PointShown(star), "退出子区限制后可查看无子区匹配的星律");

                    progress.Put(new Encounter(mapId, "legacy-astral-id", star.Name, star.Location, fit.Angle, fit.Scale,
                        record.Template, EncounterStage.Complete));
                    main.GetMethod("RefreshEncounterProgress", flags).Invoke(window, null);
                    Require(!atlas.PointShown(star) && guide.GetValue(atlas) != star &&
                        progress.Completed(mapId).Contains("legacy-astral-id"), "旧完成别名应继续隐藏星律并排除指引");
                }
            }
            finally { if (Directory.Exists(folder)) Directory.Delete(folder, true); }
        }

        private static void CheckAstraxiomOutline()
        {
            using (var icon = new Bitmap(19, 19))
            {
                using (Graphics graphics = Graphics.FromImage(icon))
                using (var orbit = new Pen(Color.White, 2))
                {
                    graphics.DrawEllipse(orbit, 1, 6, 17, 6);
                    graphics.FillEllipse(Brushes.White, 6, 4, 7, 11);
                }
                var at = new PointF(131, 117);
                byte[] clear = FromRaster(TestRaster(), new PointF(340, 390), 2.273, 0, 1).Bgr;
                byte[] weak = (byte[])clear.Clone();
                byte[] bright = (byte[])clear.Clone();
                byte[] faded = (byte[])clear.Clone();
                var random = new Random(298447);
                for (int y = -16; y <= 16; y++)
                    for (int x = -16; x <= 16; x++)
                    {
                        int alpha = Math.Abs(x) <= 9 && Math.Abs(y) <= 9 ? icon.GetPixel(x + 9, y + 9).A : 0;
                        int value = 104 + alpha * 115 / 255;
                        int index = (((int)at.Y + y) * MiniFrame.Size + (int)at.X + x) * 3;
                        clear[index] = clear[index + 1] = clear[index + 2] = (byte)value;
                        int noise = random.Next(-65, 66);
                        int textured = Math.Max(0, Math.Min(255, value + noise));
                        bright[index] = bright[index + 1] = bright[index + 2] = (byte)textured;
                        faded[index] = faded[index + 1] = faded[index + 2] = (byte)(textured - 30);
                        int terrainValue = Math.Max(0, Math.Min(255, value + noise * 85 / 65) - 30);
                        weak[index] = weak[index + 1] = weak[index + 2] = (byte)terrainValue;
                    }
                var general = new MinimapGlyph(icon, WikiFeature.ChipoPuzzle);
                var astral = new MinimapGlyph(icon, WikiFeature.Astraxiom);
                var background = new MiniFrame(weak, 1);
                Require(general.FindVisible(background, at).HasValue && !astral.FindVisible(background, at).HasValue,
                    "相近但不完整的轮廓应只在星律的检测中被排除");
                Require(astral.FindVisible(new MiniFrame(bright, 2), at).HasValue,
                    "明亮的半透明星律应能叠在复杂地形上显示");
                Require(astral.FindVisible(new MiniFrame(faded, 2), at).HasValue,
                    "较暗但轮廓可靠的星律也应显示");
                var visible = new MiniFrame(clear, 2);
                Require(astral.FindVisible(visible, at).HasValue && astral.Find(visible, at).HasValue,
                    "清晰的白色星律轮廓应继续显示");
            }
        }

        private static void CheckChallengeMarks()
        {
            string folder = Path.Combine(Path.GetTempPath(), "starbond-check-test-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(folder, "progress.json");
            try
            {
                using (var window = new MainWindow(path))
                {
                    const string map = "tc-200000";
                    var center = new PointF(340, 390);
                    var pixel = new PointF(133, 119);
                    Similarity fit = Similarity.At(2.273, 0, MiniFrame.Center, center);
                    PointF expected = new PointF(pixel.X - 5.4f, pixel.Y);
                    var site = new WikiPoint("challenge-test", "测试挑战", "challenge", new[] { "challenge-test" }, fit.Apply(expected), "挑战");
                    MainField("currentMap").SetValue(window, new MapDefinition(map, "测试地图", new Size(2048, 2048), null, null, null, 0, 0));
                    MainField("points").SetValue(window, new[] { site });
                    MainField("encounterPoints").SetValue(window, new[] { site });
                    MainField("storeReady").SetValue(window, true);
                    var progress = (ProgressStore)MainField("progress").GetValue(window);

                    MiniFrame ground = FromRaster(TestRaster(), center, fit.Scale, fit.Angle, 1);
                    byte[] color = WithIcon(ground, pixel, false).Bgr;
                    for (int y = 123; y <= 132; y++)
                        for (int x = 136; x <= 147; x++)
                        {
                            int index = (y * MiniFrame.Size + x) * 3;
                            color[index] = 75; color[index + 1] = 95; color[index + 2] = 62;
                        }
                    var mark = new MinimapMark(pixel, 24);
                    var match = new Dictionary<string, MinimapMark> { { site.Id, mark } };
                    Require(!ChallengeCompletion.HasCheck(new MiniFrame(color, 100), mark), "均匀绿色地形不能作为完成勾");
                    byte[] tintedGround = (byte[])color.Clone();
                    for (int y = 126; y <= 128; y++)
                        for (int x = 139; x <= 142; x++)
                        {
                            int index = (y * MiniFrame.Size + x) * 3;
                            tintedGround[index] = 142; tintedGround[index + 1] = 205; tintedGround[index + 2] = 100;
                        }
                    Require(!ChallengeCompletion.HasCheck(new MiniFrame(tintedGround, 120), mark), "一小块偏青地形不能作为完成勾");

                    var strokes = new[] { new Point(139, 127), new Point(140, 128), new Point(141, 127), new Point(142, 126) };
                    foreach (Point stroke in strokes)
                    {
                        int index = (stroke.Y * MiniFrame.Size + stroke.X) * 3;
                        color[index] = 125; color[index + 1] = 163; color[index + 2] = 121;
                    }
                    Require(ChallengeCompletion.HasCheck(new MiniFrame(color, 160), mark), "普通绿色完成勾仍应识别");
                    Color[] tintedCheck = { Color.FromArgb(96, 202, 137), Color.FromArgb(121, 219, 162),
                        Color.FromArgb(115, 218, 156), Color.FromArgb(108, 214, 150) };
                    for (int i = 0; i < strokes.Length; i++)
                    {
                        int index = (strokes[i].Y * MiniFrame.Size + strokes[i].X) * 3;
                        color[index] = tintedCheck[i].B; color[index + 1] = tintedCheck[i].G; color[index + 2] = tintedCheck[i].R;
                    }
                    MethodInfo apply = typeof(MainWindow).GetMethod("CheckChallengeCompletion", BindingFlags.Instance | BindingFlags.NonPublic);
                    Action<byte[], long> verify = (sample, time) => apply.Invoke(window, new object[] { new MiniFrame(sample, time), fit,
                        progress.Records(map).ToArray(), match });
                    verify(color, 400);
                    Require(!progress.Records(map).Any(), "单帧绿勾不能保存完成状态");
                    verify(tintedGround, 600);
                    verify(color, 800);
                    Require(!progress.Records(map).Any(), "被无绿勾画面打断后应重新确认");
                    verify(color, 1000);
                    Require(progress.Completed(map).Contains(site.Id), "偏青绿勾得到连续确认后应隐藏并保存对应点位");

                    var neighbor = new WikiPoint("challenge-neighbor", "相邻挑战", "challenge", new[] { "challenge-neighbor" },
                        fit.Apply(new PointF(pixel.X + 5.6f, pixel.Y)), "挑战");
                    MainField("points").SetValue(window, new[] { site, neighbor });
                    MainField("encounterPoints").SetValue(window, new[] { site, neighbor });
                    match.Add(neighbor.Id, mark);
                    verify(color, 1200);
                    verify(color, 1400);
                    Require(!progress.Completed(map).Contains(neighbor.Id), "已完成挑战仍显示的绿勾不能用于完成相邻点位");
                    MainField("points").SetValue(window, new[] { site });
                    MainField("encounterPoints").SetValue(window, new[] { site });
                    typeof(MainWindow).GetMethod("UndoLastAutomaticEncounter", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(window, null);
                    verify(color, 1600);
                    verify(color, 1800);
                    var reopened = new ProgressStore(path);
                    reopened.Load();
                    Require(!reopened.Completed(map).Contains(site.Id) && reopened.Records(map).Single().IgnoreChallengeCheck,
                        "撤销后应保留人工状态，持续显示的同一绿勾不能立刻覆盖它");

                    var pipeline = new WikiPoint("challenge-pipeline", "完整轮廓测试", "challenge", new string[0], fit.Apply(pixel), "挑战");
                    MainField("points").SetValue(window, new[] { pipeline });
                    MainField("encounterPoints").SetValue(window, new[] { pipeline });
                    MainField("tracking").SetValue(window, fit);
                    MainField("stable").SetValue(window, 3);
                    byte[] rendered;
                    using (Bitmap icon = WikiClient.LoadFeatureIcon(WikiFeature.ExplorationChallenge, CancellationToken.None))
                    {
                        rendered = RenderMinimapGlyph(ground, pixel, icon);
                        var glyph = new MinimapGlyph(icon, pipeline.Feature);
                        ((Dictionary<WikiFeature, MinimapGlyph>)MainField("minimapGlyphs").GetValue(window)).Add(pipeline.Feature, glyph);
                        var measured = glyph.FindVisible(new MiniFrame(rendered, 1100), pixel);
                        Require(measured.HasValue && measured.Value.Size >= 18, "发布包挑战图案应被完整轮廓识别");
                        int checkX = (int)Math.Round(measured.Value.Center.X + measured.Value.Size * .28);
                        int checkY = (int)Math.Round(measured.Value.Center.Y + measured.Value.Size * .38);
                        for (int y = checkY - 2; y <= checkY + 2; y++)
                            for (int x = checkX - 2; x <= checkX + 4; x++)
                            {
                                int at = (y * MiniFrame.Size + x) * 3;
                                rendered[at] = rendered[at + 1] = rendered[at + 2] = 64;
                            }
                        foreach (Point offset in new[] { new Point(-1, -1), new Point(0, 0), new Point(1, -1), new Point(2, -2) })
                        {
                            int at = ((checkY + offset.Y) * MiniFrame.Size + checkX + offset.X) * 3;
                            rendered[at] = 126; rendered[at + 1] = 226; rendered[at + 2] = 120;
                        }
                        MiniFrame composite = new MiniFrame(rendered, 1120);
                        var withCheck = glyph.FindVisible(composite, pixel);
                        Require(withCheck.HasValue && ChallengeCompletion.HasCheck(composite, withCheck.Value),
                            "绿勾合成样本应可识别，原匹配：" + measured.Value.Center + "/" + measured.Value.Size +
                            "；合成匹配：" + (withCheck.HasValue ? withCheck.Value.Center + "/" + withCheck.Value.Size : "无"));
                    }
                    MethodInfo checkPipeline = typeof(MainWindow).GetMethod("CheckEncounters", BindingFlags.Instance | BindingFlags.NonPublic);
                    checkPipeline.Invoke(window, new object[] { new MiniFrame(rendered, 1120) });
                    Require(((HashSet<string>)MainField("previousChallengeChecks").GetValue(window)).Contains(pipeline.Id), "首帧应匹配挑战轮廓和绿勾");
                    Require(!progress.Completed(map).Contains(pipeline.Id), "完整识别中单帧绿勾不能写入");
                    checkPipeline.Invoke(window, new object[] { new MiniFrame(rendered, 1160) });
                    var pipelineReopened = new ProgressStore(path);
                    Require(pipelineReopened.Load() == null && pipelineReopened.Completed(map).Contains(pipeline.Id),
                        "完整识别连续绿勾后应持久保存完成状态");
                }
            }
            finally { if (File.Exists(path)) File.Delete(path); if (Directory.Exists(folder)) Directory.Delete(folder); }
        }

        private static FieldInfo MainField(string name) { return typeof(MainWindow).GetField(name, BindingFlags.Instance | BindingFlags.NonPublic); }

        private static void CheckProgress()
        {
            string folder = Path.Combine(Path.GetTempPath(), "starbond-self-test-" + Guid.NewGuid().ToString("N"));
            string local = Path.Combine(folder, "progress.json"), backup = Path.Combine(folder, "wiki.json");
            Directory.CreateDirectory(folder);
            try
            {
                var progress = new ProgressStore(local);
                const string map = "tc-200000", other = "tc-100000", recordKey = "worldmap_200.json:200006";
                File.WriteAllText(local, "{\"schemaVersion\":\"starbond-explore-local/1\",\"sourcePackageVersion\":\"3217420\",\"maps\":{},\"encounters\":[]}");
                Require(progress.Load() == null && progress.HiddenOnMinimap(map).Count == 0, "旧版存档应从空隐藏状态加载");
                const string boundKey = "wiki-bound-test";
                var pending = new Encounter(map, recordKey, "村庄节点", new PointF(1311, 680), 0, 2.273, new byte[IconTemplate.ByteCount], EncounterStage.Pending,
                    boundKey);
                progress.Put(pending);
                Require(new FileInfo(local).Length > 0 && progress.Completed(map).Count == 0, "待核对的本机点与关联点均应保持可见");
                progress.Put(pending.WithStage(EncounterStage.Complete));
                progress.RememberMinimapVisibility(map, new[] { "temporarily-hidden" }, new string[0]);
                string json = "{\"schemaVersion\":\"azpr-public-map-progress/1\",\"sourcePackageVersion\":\"3217420\",\"maps\":{\"tc-200000\":[\"same-key\",\"same-key\"],\"tc-100000\":[\"another-key\"]}}";
                File.WriteAllText(backup, json);
                Require(progress.Import(backup) == 2 && progress.Import(backup) == 0 && File.ReadAllText(backup) == json, "备份需只读、去重及可重复合并");
                var reopened = new ProgressStore(local);
                reopened.Load();
                Require(reopened.Completed(map).SetEquals(new[] { "same-key", recordKey, boundKey }) && reopened.Completed(other).SetEquals(new[] { "another-key" }),
                    "重开后未恢复本机记录关联和分地图进度");
                Require(reopened.HiddenOnMinimap(map).SetEquals(new[] { "temporarily-hidden" }) && reopened.HiddenOnMinimap(other).Count == 0,
                    "导入完成记录时应保存已记住的隐藏点位，且分地图隔离");
                reopened.Put(reopened.Records(map).Single().WithStage(EncounterStage.Registered));
                Require(reopened.Completed(map).SetEquals(new[] { "same-key" }), "撤销必须保留导入的键");
                byte[] prior = File.ReadAllBytes(local);
                File.WriteAllText(backup, json.Replace("3217420", "2302423"));
                bool rejected = false;
                try { reopened.Import(backup); }
                catch (InvalidDataException) { rejected = true; }
                Require(rejected && prior.SequenceEqual(File.ReadAllBytes(local)), "版本不一致必须完整拒绝且保留进度");
                var malformed = JsonFields.Parse(prior);
                malformed["minimapHidden"] = "invalid";
                File.WriteAllText(local, JsonFields.Serializer().Serialize(malformed));
                Require(reopened.Load() != null && reopened.Completed(map).SetEquals(new[] { "same-key" }) &&
                    reopened.HiddenOnMinimap(map).Count == 0, "隐藏记忆损坏时应提示，仍可读取已完成记录");
                malformed["minimapHidden"] = new Dictionary<string, object> { { map, new[] { "valid-hidden" } }, { other, new[] { 42 } } };
                File.WriteAllText(local, JsonFields.Serializer().Serialize(malformed));
                Require(reopened.Load() != null && reopened.HiddenOnMinimap(map).Contains("valid-hidden") && reopened.HiddenOnMinimap(other).Count == 0,
                    "某张地图的隐藏状态损坏不应清除其他地图的有效记忆");
            }
            finally { File.Delete(backup); File.Delete(local); Directory.Delete(folder); }
        }

        private static void CheckSavedAutomaticRecovery()
        {
            string folder = Path.Combine(Path.GetTempPath(), "starbond-recovery-" + Guid.NewGuid().ToString("N"));
            string local = Path.Combine(folder, "progress.json");
            const string map = "tc-200000", otherMap = "tc-100000";
            Directory.CreateDirectory(folder);
            try
            {
                var progress = new ProgressStore(local);
                string template = Convert.ToBase64String(new byte[IconTemplate.ByteCount]);
                var entries = new[] { "old-alias", "import-alias", "manual-alias", "unrelated" }.Select(key =>
                    new { map = map, key = key, label = key, x = 500, y = 500, angle = 0, scale = 1, template = template, stage = (int)EncounterStage.Complete });
                File.WriteAllText(local, JsonFields.Serializer().Serialize(new { schemaVersion = "starbond-explore-local/1",
                    sourcePackageVersion = WikiClient.Version, maps = new Dictionary<string, string[]> {
                        { map, new[] { "import-id" } }, { otherMap, new[] { "other-completed" } } }, encounters = entries }));
                progress.Load();

                progress.Put(new Encounter(map, "manual-id", "手动", new PointF(500, 500), 0, 1, null, EncounterStage.Complete));
                var sampledManual = new Encounter(map, "sampled-manual", "手动模板", new PointF(500, 500), 0, 1,
                    new byte[IconTemplate.ByteCount], EncounterStage.Pending).CompleteManually();
                progress.Put(sampledManual);
                var old = progress.Records(map).Single(record => record.Key == "old-alias");
                var imported = progress.Records(map).Single(record => record.Key == "import-alias");
                var manualAlias = progress.Records(map).Single(record => record.Key == "manual-alias");
                var point = new WikiPoint("new-id", "旧挑战", "challenge", new[] { "old-alias" }, old.Location, "挑战");
                var match = typeof(MainWindow).GetMethod("MatchesEncounterPoint", BindingFlags.Static | BindingFlags.NonPublic);
                var keys = typeof(MainWindow).GetMethod("RecoveryKeys", BindingFlags.Static | BindingFlags.NonPublic);
                Require((bool)match.Invoke(null, new object[] { old, point }), "旧存档别名应能找到当前点位");
                var reveal = (string[])keys.Invoke(null, new object[] { old, point });
                Require(new HashSet<string>(reveal).SetEquals(new[] { "new-id", "old-alias" }), "恢复须同时识别当前 ID 与旧别名");
                Require(!progress.RestoreAutomaticCompletion(imported, new[] { "import-alias", "import-id" }) &&
                    !progress.RestoreAutomaticCompletion(manualAlias, new[] { "manual-alias", "manual-id" }) &&
                    !progress.RestoreAutomaticCompletion(sampledManual, new[] { "sampled-manual" }),
                    "导入记录、手动标记及手动完成的样本都必须保留");
                progress.RememberMinimapVisibility(map, reveal.Concat(new[] { "unrelated" }), new string[0]);
                progress.SaveMinimapVisibility();
                byte[] before = File.ReadAllBytes(local);
                bool failed = false;
                using (var locked = File.Open(local, FileMode.Open, FileAccess.Read, FileShare.Read))
                {
                    try { progress.RestoreAutomaticCompletion(old, reveal, point.Id); }
                    catch (IOException) { failed = true; }
                }
                Require(failed && before.SequenceEqual(File.ReadAllBytes(local)) && progress.Records(map).Contains(old) &&
                    reveal.All(progress.HiddenOnMinimap(map).Contains), "写失败须回滚已完成与隐藏状态");
                Require(progress.RestoreAutomaticCompletion(old, reveal, point.Id) && !progress.RestoreAutomaticCompletion(old, reveal, point.Id),
                    "只能恢复仍有效的选中记录");
                var reopened = new ProgressStore(local);
                reopened.Load();
                var restored = reopened.Records(map).Single(record => record.Key == "old-alias");
                Require(restored.Stage == EncounterStage.Registered && restored.IgnoreChallengeCheck && restored.WikiPointKey == point.Id &&
                    reopened.HiddenOnMinimap(map).SetEquals(new[] { "unrelated" }) &&
                    reopened.Completed(map).SetEquals(new[] { "import-id", "import-alias", "manual-id", "manual-alias", "unrelated", "sampled-manual" }) &&
                    reopened.Completed(otherMap).SetEquals(new[] { "other-completed" }), "重启应仅恢复选中的点，并保留同图及其他地图现有进度");
            }
            finally { Directory.Delete(folder, true); }
        }

        private static void CheckCaptureQueue()
        {
            var queue = new CaptureQueue();
            var oldWindow = new WindowIdentity(new IntPtr(1), 40);
            var newWindow = new WindowIdentity(new IntPtr(2), 40);
            CaptureQueue.Request old = queue.Start(oldWindow, 100);
            Require(old != null && queue.Busy && queue.Overdue(101), "阻塞读取必须过期");
            queue.Reset();
            CaptureQueue.Request mapReload = queue.Start(oldWindow, 260);
            Require(mapReload != null && queue.Busy, "旧地图读取不能一直占用重载后的采集");
            queue.Reset();
            Require(queue.Start(oldWindow, 300) == null, "同一个窗口的阻塞读取必须有上限");
            CaptureQueue.Request afterReconnect = queue.Start(newWindow, 450);
            Require(afterReconnect != null, "旧 HWND 阻塞时仍须为新 HWND 留出采集位置");
            queue.Reset();
            Require(queue.Start(new WindowIdentity(new IntPtr(3), 40), 500) == null, "采集工作的总数必须有上限");
            Require(!queue.Finish(old, 480) && !queue.Busy, "已重置的旧帧须丢弃");
            CaptureQueue.Request fresh = queue.Start(newWindow, 640);
            Require(fresh != null && !queue.Finish(mapReload, 520) && queue.Busy, "旧帧不得影响新的活动采集");
            Require(!queue.Finish(afterReconnect, 540) && queue.Busy && queue.Finish(fresh, 580), "仅按时完成的当前帧才能用于定位");
            CaptureQueue.Request overdue = queue.Start(newWindow, 710);
            Require(overdue != null && !queue.Finish(overdue, 711), "超时帧即使在下一次计时器之前返回也必须丢弃");
        }

        private static void CheckManualEncounterCompletion()
        {
            string folder = Path.Combine(Path.GetTempPath(), "starbond-manual-encounter-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(folder, "progress.json"), backup = Path.Combine(folder, "wiki.json");
            const string region = "tc-100000", other = "tc-101000", shared = "region-explore:test-goal";
            var map = new MapDefinition(region, "测试地图", new Size(8192, 8192), null, null, null, 4, 8);
            var target = new WikiPoint("manual-a", "漏识别的奇遇", "puzzle", new[] { shared }, new PointF(3820, 3840));
            var sibling = new WikiPoint("manual-b", "同一目标的另一只", "puzzle", new[] { shared, target.Id }, new PointF(4340, 3840));
            var anchor = new WikiPoint("manual-anchor", "星脉节点", "star_node", new string[0], new PointF(3790, 4290));
            var overlappingAnchor = new WikiPoint("overlapping-anchor", "与本机奇遇重叠的节点", "star_node", new string[0], new PointF(4270, 4280));
            var sample = new byte[IconTemplate.ByteCount];
            sample[0] = 72;
            var linked = new Encounter(region, "local-linked", sibling.ToString(), sibling.Location, .2, 2.27, sample,
                EncounterStage.Pending, sibling.Id);
            var local = new Encounter(region, "local-unlinked", "本机登记奇遇", new PointF(4270, 4280), .1, 2.1, sample,
                EncounterStage.Registered);
            var unmatched = new Encounter(region, "local-unmatched", "旧点位待核对", new PointF(4020, 3910), .1, 2.1, sample,
                EncounterStage.Pending, "unmatched-wiki-key");
            Directory.CreateDirectory(folder);
            try
            {
                File.WriteAllText(path, "{\"schemaVersion\":\"starbond-explore-local/1\",\"sourcePackageVersion\":\"3217420\",\"maps\":{},\"encounters\":[]}");
                using (var window = new MainWindow(path))
                {
                    const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
                    Type main = typeof(MainWindow);
                    MethodInfo select = main.GetMethod("SelectSection", flags), pick = main.GetMethod("PickMap", flags),
                        refresh = main.GetMethod("RefreshEncounterProgress", flags), click = typeof(Control).GetMethod("OnClick", flags);
                    object encounter = Enum.Parse(main.GetNestedType("Section", BindingFlags.NonPublic), "Encounter");
                    var atlas = (AtlasView)MainField("atlas").GetValue(window);
                    var progress = (ProgressStore)MainField("progress").GetValue(window);
                    var complete = (Button)MainField("completeOnMap").GetValue(window);
                    var undo = (Button)MainField("undo").GetValue(window);
                    var status = (Label)MainField("progressStatus").GetValue(window);
                    var points = new[] { target, sibling, anchor, overlappingAnchor };
                    progress.Load();
                    progress.RememberMinimapVisibility(region, new[] { target.Id }, new string[0]);
                    progress.Put(linked);
                    progress.Put(local);
                    progress.Put(unmatched);
                    MainField("storeReady").SetValue(window, true);
                    MainField("currentMap").SetValue(window, map);
                    MainField("points").SetValue(window, points);
                    MainField("encounterPoints").SetValue(window, new[] { target, sibling });
                    window.Size = new Size(880, 710);
                    var handle = window.Handle;
                    main.GetMethod("ShowLayout", flags).Invoke(window, new object[] { Rectangle.Empty });
                    atlas.Points = points;
                    atlas.SetMap(map, CancellationToken.None);
                    atlas.Zoom(3);
                    select.Invoke(window, new[] { encounter });
                    refresh.Invoke(window, null);
                    Require(atlas.ShowsLocalEncounter(unmatched) && !atlas.ShowsLocalEncounter(linked),
                        "旧关联点缺失时仍保留本机标记，有当前 Wiki 标点时避免重复");

                    pick.Invoke(window, new object[] { anchor.Location });
                    Require(!complete.Enabled, "传送点不能进入完成操作");
                    pick.Invoke(window, new object[] { target.Location });
                    Require(complete.Enabled && atlas.Selected == target && atlas.ClientRectangle.Contains(complete.Bounds) &&
                        !progress.Completed(region).Contains(target.Id) && !(bool)MainField("captureEnabled").GetValue(window),
                        "旧隐藏记录的点位仍可离线选择，单击只选中且按钮位于地图内");
                    MethodInfo setAir = main.GetMethod("SetAirMarking", flags);
                    setAir.Invoke(window, new object[] { true });
                    pick.Invoke(window, new object[] { target.Location });
                    setAir.Invoke(window, new object[] { false });
                    Require(!complete.Enabled, "空中标注选点不能遗留待完成操作");
                    pick.Invoke(window, new object[] { target.Location });
                    pick.Invoke(window, new object[] { new PointF(-5, -10) });
                    Require(!complete.Enabled, "点击地图边界外的留白应清空当前完成操作");
                    pick.Invoke(window, new object[] { target.Location });

                    byte[] before = File.ReadAllBytes(path);
                    using (var locked = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read))
                        click.Invoke(complete, new object[] { EventArgs.Empty });
                    Require(!progress.Completed(region).Contains(target.Id) && atlas.Selected == target && complete.Enabled &&
                        status.Text.Contains("写入失败") && before.SequenceEqual(File.ReadAllBytes(path)), "写入失败须保留选择和原有完成状态");

                    click.Invoke(complete, new object[] { EventArgs.Empty });
                    var reopened = new ProgressStore(path);
                    reopened.Load();
                    Require(!complete.Enabled && atlas.NearestPoint(target.Location) == null && atlas.NearestPoint(sibling.Location) == sibling &&
                        reopened.Completed(region).SetEquals(new[] { target.Id }) && reopened.Completed(other).Count == 0 &&
                        reopened.Records(region).Single(r => r.Key == target.Id).IsManualOnly &&
                        !(bool)MainField("captureEnabled").GetValue(window),
                        "仅所点标记应隐藏并持久保存，不牵连共享键的邻点、其他地图或采样模板");
                    Require(JsonFields.String(JsonFields.Parse(File.ReadAllBytes(path)), "schemaVersion") == "starbond-explore-local/2",
                        "有手动记录时应用受保护的新版格式，避免旧程序静默丢弃");
                    var kinds = (EncounterFilterTile[])MainField("encounterKinds").GetValue(window);
                    Require(kinds[0].CountText == "1/2" && undo.Enabled && undo.AccessibleDescription.Contains(target.Name),
                        "新完成状态应更新统计，并且撤销按钮对应这次标记");

                    using (var locked = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read))
                        click.Invoke(undo, new object[] { EventArgs.Empty });
                    Require(progress.Completed(region).Contains(target.Id) && !atlas.PointShown(target) &&
                        undo.Enabled && status.Text.Contains("撤销失败"), "撤销写入失败须保留完成状态、临时显隐和重试入口");
                    click.Invoke(undo, new object[] { EventArgs.Empty });
                    reopened.Load();
                    Require(reopened.Completed(region).Count == 0 && !reopened.HiddenOnMinimap(region).Contains(target.Id) &&
                        atlas.NearestPoint(target.Location) == target && kinds[0].CountText == "0/2" && !undo.Enabled,
                        "撤销须清除手动记录和目标的临时隐藏，并立即恢复点位");

                    pick.Invoke(window, new object[] { sibling.Location });
                    click.Invoke(complete, new object[] { EventArgs.Empty });
                    var retained = progress.Records(region).Single(r => r.Key == linked.Key);
                    Require(retained.Stage == EncounterStage.Complete && retained.Template.SequenceEqual(sample) &&
                        retained.WikiPointKey == sibling.Id && retained.Scale == linked.Scale && retained.StageBeforeManualCompletion == EncounterStage.Pending,
                        "有明确关联的旧记录应复用真实的图案及定位数据");
                    reopened.Load();
                    Require(reopened.Records(region).Single(r => r.Key == linked.Key).StageBeforeManualCompletion == EncounterStage.Pending,
                        "重开后仍应保留手动完成前的记录状态");
                    click.Invoke(undo, new object[] { EventArgs.Empty });
                    var restored = progress.Records(region).Single(r => r.Key == linked.Key);
                    Require(restored.Stage == EncounterStage.Pending && !restored.IgnoreChallengeCheck && atlas.NearestPoint(sibling.Location) == sibling,
                        "撤销后应恢复待核对状态和原识别设置");

                    pick.Invoke(window, new object[] { local.Location });
                    Require(complete.Enabled && atlas.SelectedLocal == local &&
                        ((Label)MainField("encounterImageName").GetValue(window)).Text == local.Label,
                        "已画在地图上的本机登记点也能选中，并显示自己的图片区");
                    click.Invoke(complete, new object[] { EventArgs.Empty });
                    Require(atlas.PickLocalEncounter(local.Location) == null && progress.Completed(region).Contains(local.Key),
                        "完成本机登记点后应隐藏其图标");

                    pick.Invoke(window, new object[] { target.Location });
                    click.Invoke(complete, new object[] { EventArgs.Empty });
                    File.WriteAllText(backup, "{\"schemaVersion\":\"azpr-public-map-progress/1\",\"sourcePackageVersion\":\"3217420\"," +
                        "\"maps\":{\"tc-100000\":[\"region-explore:test-goal\"]}}");
                    progress.Import(backup);
                    refresh.Invoke(window, null);
                    click.Invoke(undo, new object[] { EventArgs.Empty });
                    Require(progress.Imported(region, shared) && atlas.IsCompleted(target) && atlas.IsCompleted(sibling) &&
                        !progress.Records(region).Any(r => r.Key == target.Id) && progress.Completed(region).Contains(local.Key),
                        "撤销只处理最近的手动标记，须保留随后导入的共享完成键及之前的手动点");
                }
            }
            finally
            {
                if (File.Exists(path)) File.Delete(path);
                if (File.Exists(backup)) File.Delete(backup);
                Directory.Delete(folder);
            }
        }

        private static void CheckEncounterWorkspace()
        {
            const BindingFlags instance = BindingFlags.Instance | BindingFlags.NonPublic;
            const BindingFlags statics = BindingFlags.Static | BindingFlags.NonPublic;
            var main = typeof(MainWindow);
            string folder = Path.Combine(Path.GetTempPath(), "starbond-encounter-workspace-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(folder, "progress.json"), settings = Path.Combine(folder, "map-tools.json");
            string imagePath = null;
            Directory.CreateDirectory(folder);
            try
            {
                File.WriteAllText(settings, "{\"schemaVersion\":\"starbond-map-tools/1\",\"sourcePackageVersion\":\"3217420\"," +
                    "\"starLevel\":32,\"catches\":{},\"aerial\":[]}");
                var state = new MapToolState(settings);
                state.Load();
                Require(state.GuideHotkey == Keys.F7 && state.StarLevel == 32, "缺少快捷键的旧设置应默认使用 F7");
                Keys shortcut = Keys.Control | Keys.Shift | Keys.D4;
                var legacy = JsonFields.Parse(File.ReadAllBytes(settings));
                legacy["encounterHotkey"] = (int)shortcut;
                File.WriteAllText(settings, JsonFields.Serializer().Serialize(legacy));
                state.Load();
                Require(state.GuideHotkey == shortcut, "旧版仅设置奇遇快捷键时，应沿用已自定义的组合");
                legacy["chipoHotkey"] = (int)Keys.F7;
                File.WriteAllText(settings, JsonFields.Serializer().Serialize(legacy));
                state.Load();
                Require(state.GuideHotkey == shortcut, "旧版奇波键为默认 F7 时，应优先保留自定义的奇遇键");
                legacy["chipoHotkey"] = (int)Keys.G;
                File.WriteAllText(settings, JsonFields.Serializer().Serialize(legacy));
                state.Load();
                Require(state.GuideHotkey == Keys.G, "两项旧设置均存在时，应沿用原奇波快捷键");
                state.SetAerial("tc-100000", "marker", true);
                state.SetGuideHotkey(shortcut);
                var shared = JsonFields.Parse(File.ReadAllBytes(settings));
                Require((int)shared["guideHotkey"] == (int)shortcut && (int)shared["chipoHotkey"] == (int)shortcut,
                    "设置共享快捷键后，应同步写入供旧版读取的奇波快捷键");
                shared["chipoHotkey"] = (int)Keys.G;
                File.WriteAllText(settings, JsonFields.Serializer().Serialize(shared));
                state.Load();
                Require(state.GuideHotkey == shortcut && state.IsAerial("tc-100000", "marker") &&
                    EncounterShortcut.Display(shortcut) == "Ctrl+Shift+4" && EncounterShortcut.MatchesMessage(shortcut, (0x34 << 16) | 6) &&
                    !EncounterShortcut.MatchesMessage(shortcut, (0x34 << 16) | 2) &&
                    !EncounterShortcut.IsValid(Keys.Alt | Keys.F4, true) && !EncounterShortcut.IsValid(Keys.Control | Keys.F12, true),
                    "共享快捷键应保存组合键，屏蔽无效和系统保留的组合");
                Require(EncounterShortcut.Display(Keys.G) == "G" &&
                    EncounterShortcut.MatchesMessage(Keys.G, (long)Keys.G << 16) &&
                    !EncounterShortcut.MatchesMessage(Keys.G, ((long)Keys.G << 16) | 2) &&
                    EncounterShortcut.IsValid(Keys.D0, true) && EncounterShortcut.IsValid(shortcut, true) &&
                    !EncounterShortcut.IsValid(Keys.F8, true) && !EncounterShortcut.IsValid(Keys.F12, true),
                    "共享快捷键支持字母和数字单键，并保留扫描停止和系统键");
                state.SetGuideHotkey(Keys.None);
                state.Load();
                Require(state.GuideHotkey == Keys.None, "停用共享快捷键后重开仍应停用");
                var malformed = JsonFields.Parse(File.ReadAllBytes(settings));
                malformed["guideHotkey"] = "无效共享键";
                malformed["encounterHotkey"] = "旧版无效值";
                malformed["chipoHotkey"] = (int)Keys.F8;
                File.WriteAllText(settings, JsonFields.Serializer().Serialize(malformed));
                state.Load();
                Require(state.GuideHotkey == Keys.F7 &&
                    state.StarLevel == 32 && state.IsAerial("tc-100000", "marker"),
                    "无效的快捷键字段应回退到默认值，并保留其他本机设置");

                using (var window = new MainWindow(path))
                {
                    string id = "tc-100000";
                    var map = new MapDefinition(id, "测试地图", new Size(8192, 8192), null, null, null, 4, 8);
                    var current = new WikiPoint("test-current", "当前指引", "puzzle", new string[0], new PointF(3920, 4020));
                    var picked = new WikiPoint("test-picked", "另一个手选点", "puzzle", new string[0], new PointF(4140, 4020));
                    var points = new[] { current, picked };
                    var atlas = (AtlasView)MainField("atlas").GetValue(window);
                    var progress = (ProgressStore)MainField("progress").GetValue(window);
                    var preview = (PictureBox)MainField("encounterImage").GetValue(window);
                    var chooseImage = (Button)MainField("chooseEncounterImage").GetValue(window);
                    var imageName = (Label)MainField("encounterImageName").GetValue(window);
                    var imageHint = (Label)MainField("encounterImageHint").GetValue(window);
                    var action = (Button)MainField("completeGuided").GetValue(window);
                    var undo = (Button)MainField("undo").GetValue(window);
                    var more = (Button)MainField("toggleEncounterOptions").GetValue(window);
                    var controls = (Panel)MainField("encounterControls").GetValue(window);
                    var imagePane = (Panel)MainField("encounterImagePane").GetValue(window);
                    MethodInfo layout = main.GetMethod("ShowLayout", instance);
                    window.Size = new Size(1600, 950);
                    var handle = window.Handle;
                    layout.Invoke(window, new object[] { Rectangle.Empty });
                    MainField("storeReady").SetValue(window, true);
                    MainField("currentMap").SetValue(window, map);
                    MainField("points").SetValue(window, points);
                    MainField("encounterPoints").SetValue(window, points);
                    atlas.SetMap(map, CancellationToken.None);
                    atlas.Points = points;
                    PointF player = new PointF(3950, 4000);
                    atlas.Fix(player, 2.273, true);
                    var lockedPosition = new Similarity(1, 0, player.X - MiniFrame.Center.X, player.Y - MiniFrame.Center.Y);
                    MainField("tracking").SetValue(window, lockedPosition);
                    var frame = FromRaster(TestRaster(), new PointF(340, 390), 2.273, 0, AppClock.Now);
                    MainField("latest").SetValue(window, frame);
                    MainField("lastSuccessfulCapture").SetValue(window, frame.Tick);

                    var priorRecord = new Encounter(id, "local-prior", current.Name, current.Location, 0, 1,
                        new byte[IconTemplate.ByteCount], EncounterStage.Registered, current.Id);
                    progress.Put(priorRecord);
                    main.GetMethod("RefreshEncounterProgress", instance).Invoke(window, null);
                    var makePath = main.GetMethod("EncounterImagePath", instance);
                    imagePath = (string)makePath.Invoke(window, new object[] { id, priorRecord.Key });
                    string foreignPath = (string)makePath.Invoke(window, new object[] { "tc-101000", priorRecord.Key });
                    Require(imagePath != foreignPath && imagePath != (string)makePath.Invoke(window, new object[] { id, picked.Id }),
                        "图片应按地图与精确点位隔离");
                    using (var bytes = new MemoryStream())
                    using (var image = new Bitmap(64, 32))
                    {
                        image.Save(bytes, System.Drawing.Imaging.ImageFormat.Png);
                        main.GetMethod("SaveEncounterImage", statics).Invoke(null, new object[] { imagePath, bytes.ToArray() });
                    }

                    main.GetMethod("SelectSection", instance).Invoke(window, new[] { Enum.Parse(MainField("section").FieldType, "Encounter") });
                    layout.Invoke(window, new object[] { Rectangle.Empty });
                    Require(imagePane.Left > controls.Right && imagePane.Top == controls.Top &&
                        controls.Controls.Find("encounterActions", false).Single().Bottom <= controls.Bottom,
                        "宽窗口应能在左侧操作，并在同一行显示右侧的奇遇图片");
                    Require(action.Enabled && !undo.Enabled && atlas.GuideTarget == current &&
                        imageName.Text == current.Name && preview.Image != null && preview.Image.Size == new Size(64, 32) &&
                        chooseImage.Text == "更换图片",
                        "本机记录关联到 Wiki 后，当前指引仍能找到原来为它保存的图片");
                    main.GetMethod("PickMap", instance).Invoke(window, new object[] { picked.Location });
                    string hint = ((Label)MainField("encounterHint").GetValue(window)).Text;
                    Require(atlas.Selected == picked && atlas.GuideTarget == current && imageName.Text == picked.Name &&
                        preview.Image == null && imageHint.Text.Contains("没有图片") && hint.Contains(current.Name) && hint.Contains(picked.Name),
                        "手选点可查看自己的图片，界面仍提示实际指引的另一个目标");

                    string addedPath = (string)makePath.Invoke(window, new object[] { id, picked.Id });
                    var photoTimer = (System.Windows.Forms.Timer)MainField("windowPulse").GetValue(window);
                    MethodInfo tickPhoto = typeof(System.Windows.Forms.Timer).GetMethod("OnTick", instance);
                    Action refreshPhoto = () =>
                    {
                        MainField("nextEncounterImageCheck").SetValue(window, 0L);
                        tickPhoto.Invoke(photoTimer, new object[] { EventArgs.Empty });
                    };
                    try
                    {
                        File.Copy(imagePath, addedPath);
                        refreshPhoto();
                        Require(atlas.Selected == picked && preview.Image != null && preview.Image.Size == new Size(64, 32),
                            "外部导入配图后，当前点位应原地刷新");
                        using (var replacement = new Bitmap(80, 40))
                        using (var bytes = new MemoryStream())
                        {
                            replacement.Save(bytes, System.Drawing.Imaging.ImageFormat.Png);
                            main.GetMethod("SaveEncounterImage", statics).Invoke(null, new object[] { addedPath, bytes.ToArray() });
                        }
                        refreshPhoto();
                        Require(atlas.Selected == picked && preview.Image.Size == new Size(80, 40),
                            "外部替换配图后，应原地显示新图片");
                    }
                    finally { File.Delete(addedPath); }

                    main.GetMethod("CompleteCurrentEncounter", instance).Invoke(window, null);
                    Require(progress.Completed(id).SetEquals(new[] { picked.Id }) && atlas.GuideTarget == current &&
                        action.Text.Contains("F7"), "完成当前点应优先处理手选点，并在按钮显示共享的 F7");
                    main.GetMethod("UndoLastEncounterCompletion", instance).Invoke(window, null);
                    main.GetMethod("PickMap", instance).Invoke(window, new object[] { picked.Location });

                    MethodInfo complete = main.GetMethod("CompleteGuidedEncounter", instance);
                    MainField("sceneChangePending").SetValue(window, true);
                    main.GetMethod("UpdateMapGuide", instance).Invoke(window, null);
                    complete.Invoke(window, null);
                    Require(progress.Completed(id).Count == 0 && atlas.GuideTarget == null && !action.Enabled &&
                        ((Label)MainField("encounterHint").GetValue(window)).Text.Contains("场景切换"),
                        "传送加载期间应暂停显示指引及完成按钮，同时保留手选点");
                    MainField("sceneChangePending").SetValue(window, false);
                    main.GetMethod("UpdateMapGuide", instance).Invoke(window, null);
                    complete.Invoke(window, null);
                    Require(progress.Completed(id).SetEquals(new[] { current.Id }) && atlas.GuideTarget == picked &&
                        undo.Enabled && undo.AccessibleDescription.Contains(current.Name) &&
                        ((Label)MainField("manualCompletionStatus").GetValue(window)).Text.Contains(current.Name),
                        "完成操作应保存正在指引的点，再切到下一个目标，并显示可撤销的点名");
                    main.GetMethod("UndoLastEncounterCompletion", instance).Invoke(window, null);
                    Require(progress.Completed(id).Count == 0 && atlas.GuideTarget == current && !undo.Enabled,
                        "一次撤销应恢复刚完成的点和最近指引");
                    MainField("lastSuccessfulCapture").SetValue(window, long.MinValue / 2);
                    complete.Invoke(window, null);
                    Require(progress.Completed(id).Count == 0, "过期画面不可完成指引点");

                    window.Size = new Size(560, 680);
                    layout.Invoke(window, new object[] { Rectangle.Empty });
                    Require(imagePane.Top >= controls.Bottom && imagePane.Left == controls.Left && imagePane.Width == controls.Width,
                        "窄窗口应把图片放在功能区下方，保持完整宽度");
                    int collapsedHeight = controls.Height;
                    MethodInfo click = typeof(Control).GetMethod("OnClick", instance);
                    Require(!(bool)MainField("encounterOptionsOpen").GetValue(window) && more.Text == "更多奇遇选项" &&
                        action.Parent == undo.Parent && undo.Parent == more.Parent, "默认收起次级动作并保留完成和撤销入口");
                    click.Invoke(more, new object[] { EventArgs.Empty });
                    Control options = controls.Controls.Find("encounterOptions", false).Single();
                    Require((bool)MainField("encounterOptionsOpen").GetValue(window) && more.Text == "收起奇遇选项" &&
                        controls.Height > collapsedHeight && imagePane.Top >= controls.Bottom &&
                        new[] { "onlyAerial", "markAir", "encounterHotkey", "register", "importedButton" }
                            .Select(name => (Control)MainField(name).GetValue(window)).All(control => control.Parent == options &&
                                !string.IsNullOrEmpty(control.AccessibilityObject.Name)),
                        "窄布局展开后应容纳次级动作和可访问名称，并保持图片区不重叠");
                    click.Invoke(more, new object[] { EventArgs.Empty });
                    Require(controls.Height == collapsedHeight, "再次收起应恢复空间");

                    var expand = (Button)MainField("expandMap").GetValue(window);
                    var surface = (Control)MainField("mapSurface").GetValue(window);
                    window.Size = window.MinimumSize;
                    foreach (string feature in new[] { "Encounter", "Chipo", "FavoriteChipo" })
                    {
                        main.GetMethod("SelectSection", instance).Invoke(window, new[] { Enum.Parse(MainField("section").FieldType, feature) });
                        click.Invoke(expand, new object[] { EventArgs.Empty });
                        layout.Invoke(window, new object[] { Rectangle.Empty });
                        Require(surface.Height >= 160 && surface.Width >= 400, "最小窗口展开地图时保留可操作空间 " + feature);
                        click.Invoke(expand, new object[] { EventArgs.Empty });
                    }
                    var operations = (Control)MainField("operations").GetValue(window);
                    window.ClientSize = new Size(784, 529);
                    click.Invoke(expand, new object[] { EventArgs.Empty });
                    layout.Invoke(window, new object[] { Rectangle.Empty });
                    int previousToolsHeight = operations.Height;
                    window.ClientSize = new Size(784, 530);
                    layout.Invoke(window, new object[] { Rectangle.Empty });
                    Require(operations.Height >= previousToolsHeight && surface.Height >= 160,
                        "拉高展开窗口时应保留已有的功能区和地图空间");
                    click.Invoke(expand, new object[] { EventArgs.Empty });

                    main.GetMethod("SelectSection", instance).Invoke(window, new[] { Enum.Parse(MainField("section").FieldType, "Encounter") });
                    const string bundledPoint = "worldmap_100.json:300044";
                    string overridePath = (string)makePath.Invoke(window, new object[] { id, bundledPoint });
                    main.GetMethod("ShowEncounterImage", instance).Invoke(window, new object[] { id, bundledPoint, "乌咪", null });
                    Require(!File.Exists(overridePath) && preview.Image != null && preview.Image.Size == new Size(344, 325),
                        "干净存档应显示内置奇遇图");
                    try
                    {
                        File.Copy(imagePath, overridePath);
                        refreshPhoto();
                        Require(preview.Image != null && preview.Image.Size == new Size(64, 32), "个人配图应优先于内置图");
                        File.WriteAllBytes(overridePath, new byte[] { 1, 2, 3 });
                        refreshPhoto();
                        Require(preview.Image != null && preview.Image.Size == new Size(344, 325),
                            "个人图片无法解码时应还能查看内置图");
                    }
                    finally { File.Delete(overridePath); }
                    refreshPhoto();
                    Require(preview.Image != null && preview.Image.Size == new Size(344, 325), "移除个人图片后应恢复内置图");
                }
            }
            finally
            {
                if (imagePath != null && File.Exists(imagePath))
                {
                    File.Delete(imagePath);
                    string mapFolder = Path.GetDirectoryName(imagePath);
                    Directory.Delete(mapFolder);
                    Directory.Delete(Path.GetDirectoryName(mapFolder));
                }
                File.Delete(path);
                File.Delete(settings);
                Directory.Delete(folder);
            }
        }

        private sealed class CaptureProbeWindow : NativeWindow, IDisposable
        {
            internal CaptureProbeWindow()
            {
                CreateHandle(new CreateParams { Caption = "Starbond 自检窗口", Style = unchecked((int)0x90000000),
                    ExStyle = 0x08000080, X = -28000, Y = -28000, Width = GameWindow.ExpectedClient.Width, Height = GameWindow.ExpectedClient.Height });
            }
            public void Dispose() { DestroyHandle(); }
        }

        private static void CheckCaptureOptIn()
        {
            using (var probe = new CaptureProbeWindow())
            using (var current = System.Diagnostics.Process.GetCurrentProcess())
            using (var window = new MainWindow(Path.Combine(Path.GetTempPath(), "starbond-test-placeholder.json")))
            {
                var game = (GameWindow)Activator.CreateInstance(typeof(GameWindow), BindingFlags.Instance | BindingFlags.NonPublic,
                    null, new object[] { probe.Handle, (uint)current.Id }, null);
                MainField("game").SetValue(window, game);
                var queue = (CaptureQueue)MainField("captures").GetValue(window);
                MethodInfo pulse = typeof(MainWindow).GetMethod("Pulse", BindingFlags.Instance | BindingFlags.NonPublic);
                MethodInfo watch = typeof(MainWindow).GetMethod("WatchWindows", BindingFlags.Instance | BindingFlags.NonPublic);
                MethodInfo click = typeof(Control).GetMethod("OnClick", BindingFlags.Instance | BindingFlags.NonPublic);
                var tabs = (Button[])MainField("sectionButtons").GetValue(window);
                string error;
                Require(game.Available(out error), "测试窗口应符合采集尺寸");
                click.Invoke(tabs[0], new object[] { EventArgs.Empty });
                click.Invoke(MainField("connect").GetValue(window), new object[] { EventArgs.Empty });
                pulse.Invoke(window, null);
                Require(!queue.Busy && !queue.HasOutstanding(game.Identity), "只浏览、连接游戏并计时不得读取画面");
                click.Invoke(tabs[1], new object[] { EventArgs.Empty });
                pulse.Invoke(window, null);
                Require(queue.HasOutstanding(game.Identity), "主动选择定位后应调度采集");
                click.Invoke(tabs[0], new object[] { EventArgs.Empty });
                Require((bool)MainField("captureEnabled").GetValue(window), "活动会话的地图浏览仍应跟随");
                MainField("loaded").SetValue(window, true);
                probe.DestroyHandle();
                watch.Invoke(window, null);
                Require(!queue.Busy && !(bool)MainField("captureEnabled").GetValue(window), "原窗口关闭后应结束采集会话");
            }
        }

        private static void CheckOpeningLocation()
        {
            using (var probe = new CaptureProbeWindow())
            using (var process = System.Diagnostics.Process.GetCurrentProcess())
            using (var window = new MainWindow(Path.Combine(Path.GetTempPath(), "starbond-opening-location-test.json")))
            using (var raster = new MapRaster(new Bitmap(2, 2), TestRaster(), 0))
            {
                const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
                var game = (GameWindow)Activator.CreateInstance(typeof(GameWindow), flags, null,
                    new object[] { probe.Handle, (uint)process.Id }, null);
                var atlas = (AtlasView)MainField("atlas").GetValue(window);
                var map = new MapDefinition("tc-100000", "测试地图", new Size(8192, 8192), null, null, null, 4, 8);
                MainField("game").SetValue(window, game);
                MainField("catalogVerified").SetValue(window, true);
                MainField("currentMap").SetValue(window, map);
                MainField("points").SetValue(window, new WikiPoint[0]);
                MainField("raster").SetValue(window, raster);
                atlas.SetMap(map, CancellationToken.None);
                atlas.SetBounds(0, 0, 440, 360);
                atlas.Zoom(4);
                atlas.Follow = false;

                var tabs = (Button[])MainField("sectionButtons").GetValue(window);
                MethodInfo click = typeof(Control).GetMethod("OnClick", flags);
                MethodInfo fix = typeof(MainWindow).GetMethod("UseFix", flags);
                FieldInfo center = typeof(AtlasView).GetField("center", flags);
                Action<int> choose = index => click.Invoke(tabs[index], new object[] { EventArgs.Empty });
                Func<bool> pending = () => (bool)MainField("centerOnMapOpening").GetValue(window);
                PointF manual = new PointF(3880, 3890), player = new PointF(4112, 4180);
                atlas.CenterAt(manual);
                choose(2);
                Require(pending() && (bool)MainField("captureEnabled").GetValue(window) && (PointF)center.GetValue(atlas) == manual,
                    "打开寻找奇遇应开始定位，并等待有效画面");

                long now = AppClock.Now;
                MainField("latest").SetValue(window, FromRaster(TestRaster(), new PointF(420, 420), 2.273, 0, now));
                MainField("lastSuccessfulCapture").SetValue(window, now);
                var fit = new Similarity(1, 0, player.X - MiniFrame.Center.X, player.Y - MiniFrame.Center.Y);
                fix.Invoke(window, new object[] { fit, false });
                Require(!pending() && (PointF)center.GetValue(atlas) == player && !atlas.Follow,
                    "首次确认定位应居中并保留用户跟随设置");
                atlas.CenterAt(manual);
                fix.Invoke(window, new object[] { fit, false });
                Require((PointF)center.GetValue(atlas) == manual, "之后的地图拖动不应被一次性定位拉回");
                choose(3);
                Require(!pending() && (PointF)center.GetValue(atlas) == player, "打开寻找奇波应立即使用可信位置");

                MainField("latest").SetValue(window, null);
                choose(2);
                Require(pending(), "缺少新画面时应保留一次性定位请求");
                choose(0);
                Require(!pending(), "离开寻找页时应清除未完成的居中请求");
                MainField("raster").SetValue(window, null);
            }
        }

        private static void CheckBundledMapData()
        {
            string previous = WikiClient.CacheFolder;
            string scratch = Path.Combine(Path.GetTempPath(), "starbond-assets-test-" + Guid.NewGuid().ToString("N"));
            try
            {
                Require(RuntimeSetup.PrepareMapData(scratch), "可执行文件应随附地图数据");
                string portraitIndex = Path.Combine(WikiClient.CacheFolder, "chipo-portraits.txt");
                File.Delete(portraitIndex);
                string catalog = Path.Combine(WikiClient.CacheFolder, "chipo-catalog.json");
                File.WriteAllText(catalog, "{}", Encoding.UTF8);
                RuntimeSetup.PrepareMapData(scratch);
                Require(File.ReadAllLines(portraitIndex).Length == 215 && WikiClient.LoadChipoCatalog(CancellationToken.None).Length == 215,
                    "应该恢复缺失文件和被破坏的图鉴文件");
                foreach (MapDefinition map in WikiClient.LoadCatalog(CancellationToken.None))
                    using (MapRaster loaded = WikiClient.LoadRaster(map, CancellationToken.None))
                        Require(loaded.MissingTiles == 0, "发布包底图不完整 " + map.Name);
                var newbud = WikiClient.LoadCatalog(CancellationToken.None).Single(map => map.Id == "tc-100000");
                string[] pointIds = WikiClient.LoadPoints(newbud, CancellationToken.None)
                    .Where(point => point.Feature != WikiFeature.None).Select(point => point.Id).Distinct().ToArray();
                MethodInfo fileName = typeof(MainWindow).GetMethod("EncounterImageFileName", BindingFlags.Static | BindingFlags.NonPublic);
                using (Stream photos = typeof(MainWindow).Assembly.GetManifestResourceStream("StarbondMap.EncounterImages.zip"))
                {
                    Require(photos != null, "发布包应随附内置奇遇配图");
                    using (var archive = new ZipArchive(photos, ZipArchiveMode.Read))
                    {
                        Require(archive.Entries.Count == pointIds.Length && pointIds.All(id =>
                            archive.GetEntry(newbud.Id + "/" + (string)fileName.Invoke(null, new object[] { id })) != null),
                            "新芽山谷每个奇遇点应恰有一张内置配图");
                    }
                }
            }
            finally
            {
                WikiClient.CacheFolder = previous;
                if (Directory.Exists(scratch)) Directory.Delete(scratch, true);
            }
        }

        private static void CheckRecognitionSetup()
        {
            MethodInfo click = typeof(Control).GetMethod("OnClick", BindingFlags.Instance | BindingFlags.NonPublic);
            int attempts = 0;
            using (var dialog = new RecognitionSetupDialog(() => Task.FromResult(++attempts == 1 ? "Windows 安装未完成。" : null)))
            {
                var install = (Button)dialog.AcceptButton;
                Require(install.Text == "安装并继续" && ((Button)dialog.CancelButton).DialogResult == DialogResult.Cancel,
                    "安装窗口应提供安装和先用地图两个实际入口");
                click.Invoke(install, new object[] { EventArgs.Empty });
                Require(attempts == 1 && install.Enabled && install.Text == "重试安装", "安装失败后应可以重试");
                click.Invoke(install, new object[] { EventArgs.Empty });
                Require(attempts == 2 && dialog.DialogResult == DialogResult.OK, "组件就绪后应自动继续原操作");
            }
        }

        private static void CheckChipoGuideData()
        {
            ChipoSpecies[] catalog = WikiClient.LoadChipoCatalog(CancellationToken.None);
            Require(catalog.Length == 215 && catalog.Count(entry => entry.RewardGoal == 0) == 17 &&
                catalog.Count(entry => entry.Regions.Contains("tc-100000")) == 108 &&
                catalog.Count(entry => entry.Regions.Contains("tc-101000")) == 103, "公测图鉴数量或同版本配置不符");
            Require(catalog.Count(entry => entry.Name == "苗鸡") == 2 && catalog.Single(entry => entry.Number == "12A").RewardGoal == 0 &&
                ScannerProgress.NormalizeNumber("NO.012A") == "12A", "同名条目应以图鉴编号区分进度");
            Require(ScannerProgress.Describe(5, "remaining", 2).Contains("3/5") &&
                ScannerProgress.Describe(5, "undiscovered", null).Contains("未发现") &&
                ScannerProgress.Describe(5, "remaining", 6) == null &&
                ScannerProgress.Describe(0, "no_reward", null) == "无星结奖励", "扫描状态与奖励差额不符");

            MapDefinition[] maps = WikiClient.LoadCatalog(CancellationToken.None);
            WikiPoint[] valley = WikiClient.LoadPoints(maps.Single(map => map.Id == "tc-100000"), CancellationToken.None);
            WikiPoint boar = valley.Single(point => point.Id == "worldmap_100.json:200507");
            ChipoSpecies boarSpecies = catalog.Single(entry => entry.Id == "500231");
            Require(boar.ChipoStoryCondition == "狼的指引" &&
                valley.Single(point => point.Id == "worldmap_100.json:200508").ChipoStoryCondition == "迫近的阴影" &&
                valley.Single(point => point.Id == "worldmap_100.json:200965").ChipoStoryCondition == "森与雾之庭" &&
                ChipoSpawnStory.Describe(boarSpecies, boar, new MainStoryProgress("狼的指引", null)).Contains("当前主线") &&
                ChipoSpawnStory.Describe(catalog.Single(entry => entry.Id == "500360"), boar, null) == null &&
                ChipoSpawnStory.Describe(catalog.Single(entry => entry.Id == "500537"), null, null).Contains("丰饶谷地挑战"),
                "公测剧情提示应绑定到正确点位和奇波，挑战提示应明确适用入口");
            WikiPoint[] candidates = valley.Where(point => point.ChipoIds.Contains("500220")).ToArray();
            Require(candidates.Length == 10 && candidates.All(point => point.ConditionalSpawnFor("500220") && point.Id.Contains(":path:")) &&
                candidates.Any(point => Similarity.Distance(point.Location, new PointF(3150.6822f, 4895.0321f)) < .1),
                "随机候选坐标应排除控制点并沿用公测底图的换算");
            WikiPoint[] village = WikiClient.LoadPoints(maps.Single(map => map.Id == "tc-200000"), CancellationToken.None);
            Require(village.All(point => point.ChipoIds.Length == 0), "剧情奇波不能标成普通野外刷新点");
            ChipoSpecies scarecrow = catalog.Single(entry => entry.Number == "92");
            WikiPoint[] frlis = WikiClient.LoadPoints(maps.Single(map => map.Id == "tc-101000"), CancellationToken.None);
            WikiPoint[] night = frlis.Where(point => point.ChipoIds.Contains(scarecrow.Id)).ToArray();
            Require(scarecrow.InRegion("tc-101000") && night.Length > 0 &&
                night.All(point => point.ConditionalSpawnFor(scarecrow.Id)), "全部图鉴应保留，仅夜间刷新应标记为条件点");

            using (var window = new MainWindow(Path.Combine(Path.GetTempPath(), "test-placeholder-unused.json")))
            {
                FieldInfo sectionField = MainField("section");
                sectionField.SetValue(window, Enum.Parse(sectionField.FieldType, "Chipo"));
                MainField("chipoCatalog").SetValue(window, catalog);
                MainField("currentMap").SetValue(window, maps.Single(map => map.Id == "tc-100000"));
                MethodInfo sizePane = typeof(MainWindow).GetMethod("SizeMapTools", BindingFlags.Instance | BindingFlags.NonPublic);
                typeof(MainWindow).GetMethod("RefreshChipoList", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(window, null);
                var tiles = (Control)MainField("chipoTiles").GetValue(window);
                var status = (Label)MainField("chipoStatus").GetValue(window);
                const int expectedWideCount = 8;
                int wideWidth = Math.Max(150, Theme.DetailFont.Height * 9) * expectedWideCount + 12;
                sizePane.Invoke(window, new object[] { wideWidth, 240 });
                Size wide = tiles.Controls.OfType<ChipoCard>().First().Size;
                Require(wide.Width >= 144 && wide.Height >= 150 && tiles.Controls.Count == expectedWideCount && status.Text == "",
                    "宽屏图鉴应保持红框卡片尺寸并排满可用宽度");
                MainField("liveRewardReadState").SetValue(window, "实时计数已读到游戏画面，等待奖励提示");
                typeof(MainWindow).GetMethod("ShowChipoStatus", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(window, null);
                Require(status.Text.Length == 0 && tiles.Controls.OfType<ChipoCard>().Any(card => card.AccessibleName.Contains("进度未知")),
                    "后台正常等待不应占状态行，无读数的有奖励奇波显示未知");
                var options = (ContextMenuStrip)MainField("chipoOptionsMenu").GetValue(window);
                Require(options.Items.Cast<ToolStripItem>().Any(item => item.Text == "应用历史档案…") &&
                    ((Button)MainField("editCaught").GetValue(window)).Text == "修正次数" &&
                    ((Button)MainField("completeChipoSpawn").GetValue(window)).Text.Contains("F7"),
                    "历史档案应移入菜单，主界面应区分修正次数和 F7 路线");
                MethodInfo dock = typeof(MainWindow).GetMethod("ShowDockStatus", BindingFlags.Instance | BindingFlags.NonPublic);
                var gameStatus = (Label)MainField("gameStatus").GetValue(window);
                const string fullDockStatus = "游戏已停靠 · 1280×720";
                dock.Invoke(window, new object[] { fullDockStatus });
                Require(gameStatus.Text == "游戏已停靠" && gameStatus.AccessibleDescription == fullDockStatus,
                    "停靠分辨率移到游戏状态详情");
                dock.Invoke(window, new object[] { GameWindow.DockLayerUnavailable });
                Require(gameStatus.Text == GameWindow.DockLayerUnavailable && gameStatus.AccessibleDescription == null,
                    "停靠错误应显示完整原文，清除先前的成功详情");
                object selected = tiles.Controls.OfType<ChipoCard>().Last().Tag;
                MainField("chosenChipo").SetValue(window, selected);
                sizePane.Invoke(window, new object[] { (wide.Width + 6) * 2 + 10, 240 });
                Require(tiles.Controls.Count == 2 && tiles.Controls.OfType<ChipoCard>().All(
                    card => card.Width == wide.Width && card.Height <= wide.Height) &&
                    tiles.Controls.OfType<ChipoCard>().Any(card => card.Tag == selected),
                    "窗口缩窄应减少每页卡片数并保留当前选择");
                sizePane.Invoke(window, new object[] { 478, 180 });
                var compactToolbar = (TableLayoutPanel)MainField("chipoToolbar").GetValue(window);
                Require(compactToolbar.Controls["chipoFilters"].Controls["chipoPager"] != null &&
                    compactToolbar.Height + tiles.Controls.OfType<ChipoCard>().First().Height <= 180,
                    "较窄并排栏应把分页放入筛选区并完整显示首屏卡片");
                sizePane.Invoke(window, new object[] { 260, 120 });
                var toolbar = (TableLayoutPanel)MainField("chipoToolbar").GetValue(window);
                Control pager = toolbar.Controls["chipoPager"];
                Require(toolbar.GetRow(pager) == 1 && toolbar.RowStyles[1].Height >= pager.GetPreferredSize(Size.Empty).Height,
                    "窄窗分页按钮应使用独立且高度充足的一行");
                MainField("scannerProblem").SetValue(window, "扫描记录读取失败");
                MainField("liveRewardStatus").SetValue(window, "最近更新奇波 · 剩 1 次");
                typeof(MainWindow).GetMethod("ShowChipoStatus", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(window, null);
                Require(status.Text == "扫描记录读取失败", "扫描错误应覆盖旧的实时成功提示");
                MainField("chosenChipo").SetValue(window, boarSpecies);
                MainField("chosenSpawn").SetValue(window, boar);
                typeof(MainWindow).GetMethod("ShowChipoStatus", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(window, null);
                var storyHint = (Label)MainField("chipoStoryHint").GetValue(window);
                Require(storyHint.Text.Contains("狼的指引") && status.Text == "扫描记录读取失败",
                    "选择任务关联点时应显示独立剧情提示并保留扫描状态");
                const int dockedWidth = 1872;
                sizePane.Invoke(window, new object[] { dockedWidth, 260 });
                int compactPaneHeight = toolbar.Height + status.Height + storyHint.Height + 110;
                sizePane.Invoke(window, new object[] { dockedWidth, compactPaneHeight });
                var pane = (Control)MainField("chipoPane").GetValue(window);
                Require(pane.Height == compactPaneHeight && tiles.Controls.OfType<ChipoCard>().First().Height == 110,
                    "矮并排栏应缩小卡片而不是挤掉筛选和两行状态");
                MainField("chosenSpawn").SetValue(window, null);
                typeof(MainWindow).GetMethod("ShowChipoStatus", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(window, null);
                Require(storyHint.Text.Length == 0, "移开目标后不得保留上个点位的剧情提示");
            }
        }

        private static void CheckChipoPortraits()
        {
            const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
            ChipoSpecies[] catalog = WikiClient.LoadChipoCatalog(CancellationToken.None);
            using (var window = new MainWindow(Path.Combine(Path.GetTempPath(), "test-placeholder-unused.json")))
            using (var destination = new Bitmap(160, 160))
            using (var graphics = Graphics.FromImage(destination))
            {
                typeof(MainWindow).GetMethod("LoadChipoPortraits", flags).Invoke(window, null);
                var cells = (Dictionary<string, Rectangle>)MainField("portraitCells").GetValue(window);
                var atlasImage = (Bitmap)MainField("chipoPortraits").GetValue(window);
                Require(atlasImage != null && cells.Count == catalog.Length && catalog.All(species => cells.ContainsKey(species.Id)),
                    "头像清单应覆盖全部 215 个精确图鉴 ID");
                var guideCell = typeof(AtlasView).GetField("guidePortrait", flags);
                var map = new MapDefinition("id", "name", new Size(1024, 1024), null, null, null, 4, 8);
                var atlas = (AtlasView)MainField("atlas").GetValue(window);
                atlas.Size = destination.Size;
                atlas.SetMap(map, CancellationToken.None);
                atlas.Zoom(1);
                var point = new WikiPoint("spawn", "蒜鸟", "kibo", new[] { "spawn" }, new PointF(512, 512),
                    chipoIds: new[] { "500897" }, conditionalChipos: new[] { "500897" });
                WikiPoint[] markers = { point };
                var view = new RectangleF(PointF.Empty, map.Size);
                var paint = typeof(AtlasView).GetMethod("PaintGuide", flags);
                graphics.Clear(Theme.Canvas);
                atlas.SetGuide(markers, point, "500897", false);
                paint.Invoke(atlas, new object[] { graphics, view, null });
                int fallback = destination.GetPixel(85, 80).ToArgb();

                FieldInfo section = MainField("section");
                section.SetValue(window, Enum.Parse(section.FieldType, "Chipo"));
                MainField("chipoSpawns").SetValue(window, markers);
                MethodInfo updateGuide = typeof(MainWindow).GetMethod("UpdateMapGuide", flags);
                foreach (string id in new[] { "500023", "500897" })
                {
                    MainField("chosenChipo").SetValue(window, catalog.Single(species => species.Id == id));
                    updateGuide.Invoke(window, null);
                    Require((Rectangle)guideCell.GetValue(atlas) == cells[id], "切换奇波后应按精确 ID 使用对应头像格");
                }

                graphics.Clear(Theme.Canvas);
                paint.Invoke(atlas, new object[] { graphics, view, null });
                int portraitPixel = destination.GetPixel(85, 80).ToArgb();
                Require(portraitPixel != fallback && portraitPixel != Theme.Canvas.ToArgb() &&
                    atlas.PickGuideMarker(point.Location) == point, "地图应在标记上绘制头像，并仍允许选择该点");
            }
        }

        private static void CheckChipoCaptureRoute()
        {
            string folder = Path.Combine(Path.GetTempPath(), "starbond-capture-test-" + Guid.NewGuid().ToString("N"));
            try
            {
                MapDefinition[] maps = WikiClient.LoadCatalog(CancellationToken.None);
                MapDefinition map = maps.Single(item => item.Id == "tc-100000");
                MapDefinition otherMap = maps.Single(item => item.Id == "tc-101000");
                ChipoSpecies[] catalog = WikiClient.LoadChipoCatalog(CancellationToken.None);
                ChipoSpecies first = catalog.Single(item => item.Id == "500023");
                ChipoSpecies second = catalog.Single(item => item.Id == "500297");
                var speciesIds = new[] { first.Id, second.Id };
                var near = new WikiPoint("near", "近处", "monster", new string[0], new PointF(100, 150), chipoIds: speciesIds);
                var far = new WikiPoint("far", "远处", "monster", new string[0], new PointF(300, 150), chipoIds: speciesIds);
                string progress = Path.Combine(folder, "progress.json");
                using (var window = new MainWindow(progress))
                {
                    const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
                    Action<string, object[]> call = (method, args) => typeof(MainWindow).GetMethod(method, flags).Invoke(window, args);
                    MethodInfo clickEmptyAction = typeof(Control).GetMethod("OnClick", flags);
                    var atlas = (AtlasView)MainField("atlas").GetValue(window);
                    var state = (MapToolState)MainField("mapTools").GetValue(window);
                    var tabs = (Button[])MainField("sectionButtons").GetValue(window);
                    var pending = (CheckBox)MainField("pendingChipos").GetValue(window);
                    var favorites = (CheckBox)MainField("favoriteChiposOnly").GetValue(window);
                    var completeSpawn = (Button)MainField("completeChipoSpawn").GetValue(window);
                    var section = MainField("section");
                    atlas.SetMap(map, CancellationToken.None);
                    state.SetCaught(first.Id, 2);
                    MainField("mapToolsReady").SetValue(window, true);
                    MainField("chipoCatalog").SetValue(window, catalog);
                    MainField("currentMap").SetValue(window, map);
                    MainField("points").SetValue(window, new[] { near, far });
                    Require(tabs.Skip(2).Select(tab => tab.Text).SequenceEqual(new[] { "奇遇与收集", "图鉴与星结", "收藏与刷新点" }),
                        "功能区应为三项探索任务提供独立入口");
                    clickEmptyAction.Invoke(tabs[3], new object[] { EventArgs.Empty });
                    Require(section.GetValue(window).ToString() == "Chipo" && pending.Checked && !favorites.Checked &&
                        completeSpawn.Text.Contains("F7"), "图鉴入口默认进入待补齐，并显示共享快捷键");
                    call("SelectChipo", new object[] { first });
                    call("ToggleFavoriteChipo", null);
                    favorites.Checked = true;
                    Require(((ChipoSpecies[])MainField("chipoView").GetValue(window)).SequenceEqual(new[] { first }),
                        "只看收藏应按精确物种编号筛选");
                    var scanner = (Dictionary<string, ScannedChipo>)MainField("scannerProgress").GetValue(window);
                    scanner[first.Id] = ScannerProgress.Create(first, "completed", 0);
                    call("RefreshChipoList", null);
                    var tiles = (Control)MainField("chipoTiles").GetValue(window);
                    var card = tiles.Controls.OfType<ChipoCard>().Single();
                    Require(card.AccessibleName.Contains("剩 3 次") && !card.AccessibleName.Contains("已领完") &&
                        card.AccessibleDescription.Contains("本机手动") && card.AccessibleDescription.Contains("图鉴扫描 · 已领完"),
                        "手动与扫描冲突时，卡面应展示同一有效读数，详情应保留两种来源");
                    var search = (TextBox)MainField("chipoQuery").GetValue(window);
                    search.Text = "测试无匹配名";
                    Require(tiles.Controls.OfType<Label>().Single().Text.Contains("收藏中没有匹配") && atlas.GuideTarget == near,
                        "搜索空态应说明收藏无匹配，同时保留已选目标");
                    Button clearSearch = tiles.Controls.OfType<Button>().Single();
                    Require(clearSearch.Text == "清除搜索", "无搜索匹配时应显示清除搜索入口");
                    clickEmptyAction.Invoke(clearSearch, new object[] { EventArgs.Empty });
                    Require(search.Text.Length == 0 && tiles.Controls.OfType<ChipoCard>().Single().Tag == first && atlas.GuideTarget == near,
                        "点击清除搜索应恢复收藏结果和原目标");
                    string settings = Path.Combine(folder, "map-tools.json");
                    var reopened = new MapToolState(settings);
                    reopened.Load();
                    Require(reopened.IsFavoriteChipo(first.Id) && !reopened.IsFavoriteChipo(second.Id),
                        "重开后应保留收藏，并区分同名形态");
                    pending.Checked = true;
                    Require(((ChipoSpecies[])MainField("chipoView").GetValue(window)).SequenceEqual(new[] { first }),
                        "待补齐应采用卡面的手动读数，并与收藏叠加");
                    state.SetCaught(first.Id, null);
                    call("RefreshChipoList", null);
                    Require(tiles.Controls.OfType<Label>().Single().Text.Contains("收藏中暂无已确认待补齐") && atlas.GuideTarget == near,
                        "计满后应移出待补齐，现有路线保持可用");
                    Button clearPending = tiles.Controls.OfType<Button>().Single();
                    Require(clearPending.Text == "关闭待补齐", "待补齐空态应提供关闭该筛选的入口");
                    clickEmptyAction.Invoke(clearPending, new object[] { EventArgs.Empty });
                    Require(!pending.Checked && favorites.Checked && tiles.Controls.OfType<ChipoCard>().Single().AccessibleName.Contains("已领完"),
                        "关闭待补齐应恢复已领完的收藏并保留只看收藏");
                    pending.Checked = true;
                    state.SetCaught(first.Id, 2);
                    call("RefreshChipoList", null);
                    Require(atlas.GuideTarget == near, "选中收藏应指引一个真实刷新点");
                    MainField("sceneChangePending").SetValue(window, true);
                    call("CompleteCurrentChipoSpawn", null);
                    Require(atlas.GuideTarget == near, "传送中不能标记旧目标");
                    MainField("sceneChangePending").SetValue(window, false);
                    call("CompleteCurrentChipoSpawn", null);
                    Require(atlas.GuideTarget == far && atlas.PickGuideMarker(near.Location) == null &&
                        state.Caught(first.Id) == 2, "抓完后应隐藏本轮点位、继续指路，并保留星结次数");
                    Require(((Label)MainField("atlasTarget").GetValue(window)).Text.StartsWith("目标 1 · "),
                        "继续指引时，目标号码应与剩余点位的地图编号一致");
                    atlas.SetMap(otherMap, CancellationToken.None);
                    MainField("currentMap").SetValue(window, otherMap);
                    call("UpdateChipoSpawns", null);
                    Require(atlas.GuideTarget == near, "同一点位编号在其他地图应拥有独立路线");
                    atlas.SetMap(map, CancellationToken.None);
                    MainField("currentMap").SetValue(window, map);
                    call("UpdateChipoSpawns", null);
                    Require(atlas.GuideTarget == far, "返回地图应恢复本轮标记");
                    call("SelectChipo", new object[] { second });
                    Require(atlas.GuideTarget == near, "同坐标的其他物种应拥有独立路线");
                    call("SelectChipo", new object[] { first });
                    clickEmptyAction.Invoke(tabs[4], new object[] { EventArgs.Empty });
                    Require(section.GetValue(window).ToString() == "FavoriteChipo" && !pending.Checked && favorites.Checked &&
                        completeSpawn.Text.Contains("F7") && atlas.GuideTarget == far &&
                        ((ChipoSpecies[])MainField("chipoView").GetValue(window)).SequenceEqual(new[] { first }),
                        "收藏入口默认查看全部收藏，保留对应路线及同一个快捷键");
                    clickEmptyAction.Invoke(completeSpawn, new object[] { EventArgs.Empty });
                    Require(atlas.GuideTarget == null && state.Caught(first.Id) == 2,
                        "收藏中完成当前点后应结束本轮指引，并保留星结次数");
                    clickEmptyAction.Invoke(tabs[3], new object[] { EventArgs.Empty });
                    favorites.Checked = true;
                    call("UndoChipoSpawn", null);
                    Require(atlas.GuideTarget == far, "撤销应恢复最近标记");
                    call("ResetChipoRoute", null);
                    Require(atlas.GuideTarget == near, "新一轮应重新指引本地图的刷新点");
                    MainField("habitatOnly").SetValue(window, true);
                    call("CompleteCurrentChipoSpawn", null);
                    Require(atlas.GuideTarget == near, "图鉴参考点不能记作抓完");
                    call("ToggleFavoriteChipo", null);
                    reopened.Load();
                    Require(!reopened.IsFavoriteChipo(first.Id) && atlas.GuideTarget == null,
                        "只看收藏时取消收藏应立即保存并清除当前目标");
                    Button clearFavorites = tiles.Controls.OfType<Button>().Single();
                    Require(clearFavorites.Text == "关闭只看收藏", "无收藏空态应提供关闭只看收藏的入口");
                    clickEmptyAction.Invoke(clearFavorites, new object[] { EventArgs.Empty });
                    Require(!favorites.Checked && pending.Checked, "关闭只看收藏应保留其它筛选");
                    favorites.Checked = true;
                    var saved = JsonFields.Parse(File.ReadAllBytes(settings));
                    saved["favoriteChipos"] = new object[] { second.Id, "无效编号" };
                    File.WriteAllText(settings, JsonFields.Serializer().Serialize(saved));
                    reopened.Load();
                    Require(reopened.IsFavoriteChipo(second.Id) && reopened.Caught(first.Id) == 2,
                        "部分收藏记录无效时，仍应读取有效收藏与星结进度");

                    ChipoSpecies elsewhere = catalog.First(item => item.SpawnRegions.Length != 0 && !item.SpawnRegions.Contains(map.Id));
                    var mapPicker = (ComboBox)MainField("maps").GetValue(window);
                    mapPicker.Items.AddRange(maps);
                    state.ToggleFavoriteChipo(elsewhere.Id);
                    ((CheckBox)MainField("pendingChipos").GetValue(window)).Checked = false;
                    Require(((ChipoSpecies[])MainField("chipoView").GetValue(window)).Contains(elsewhere),
                        "只看收藏应包含当前地图以外的收藏");
                    call("SelectChipo", new object[] { elsewhere });
                    var preview = (MapDefinition)MainField("currentMap").GetValue(window);
                    Require(preview != map && elsewhere.SpawnRegions.Contains(preview.Id),
                        "从收藏选中其他地图的奇波应切到有真实刷新点的地图");

                    string account = new string('A', 64);
                    Guid session = state.BeginLiveRewardSession(account);
                    MainField("rewardAccount").SetValue(window, account);
                    MainField("rewardSession").SetValue(window, session);
                    Require(state.TryRecordLiveReward(session, first, 2) &&
                        state.TryRecordLiveReward(session, first, 1, associateWithAccount: false),
                        "应能模拟同会话内分别保存已核实与待核对的读数");
                    favorites.Checked = false;
                    ((CheckBox)MainField("allChipos").GetValue(window)).Checked = true;
                    search.Text = first.Name;
                    var confirmedCard = tiles.Controls.OfType<ChipoCard>().Single(item => item.Tag == first);
                    Require(confirmedCard.AccessibleName.Contains("剩 2 次") &&
                        confirmedCard.AccessibleDescription.Contains("本会话到账 · 剩 1 次 · 账号待核对"),
                        "待核对的到账应在详情可见，卡面继续使用可信账号读数");
                }
            }
            finally { if (Directory.Exists(folder)) Directory.Delete(folder, true); }
        }

        private static void CheckChipoSubregions()
        {
            ChipoSpecies[] catalog = WikiClient.LoadChipoCatalog(CancellationToken.None);
            Dictionary<int, HashSet<string>> roster = WikiClient.LoadChipoAreaRoster(catalog, CancellationToken.None);
            MapDefinition[] maps = WikiClient.LoadCatalog(CancellationToken.None);
            MapDefinition valley = maps.Single(map => map.Id == "tc-100000");
            MapPointSet data = WikiClient.LoadMapPoints(valley, CancellationToken.None);
            MapDefinition frlisMap = maps.Single(map => map.Id == "tc-101000");
            MapPointSet frlis = WikiClient.LoadMapPoints(frlisMap, CancellationToken.None);
            Require(roster.Count == 9 && data.Areas.Concat(frlis.Areas).Select(area => roster[area.Id].Count)
                .SequenceEqual(new[] { 25, 20, 13, 33, 11, 20, 15, 16, 7 }), "Wiki 九个子区名单数量或子区标识不符");
            ExplorationArea woods = data.Areas.Single(area => area.Name == "倚风林地");
            ExplorationArea plains = data.Areas.Single(area => area.Name == "狼嚎平原");
            Require(roster[woods.Id].Contains("500220") && roster[woods.Id].Contains("500126") &&
                !roster[woods.Id].Contains("500120") && roster[plains.Id].Contains("500023") &&
                !roster[plains.Id].Contains("500297"), "地区探索名单应包含吉祥物、区分同名形态，并与物理分布独立");

            using (var window = new MainWindow(Path.Combine(Path.GetTempPath(), "test-placeholder-unused.json")))
            {
                const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
                Type type = typeof(MainWindow);
                var picker = (ComboBox)MainField("chipoAreaPicker").GetValue(window);
                var nextArea = (Button)MainField("nextChipoArea").GetValue(window);
                var atlas = (AtlasView)MainField("atlas").GetValue(window);
                var all = (CheckBox)MainField("allChipos").GetValue(window);
                var pending = (CheckBox)MainField("pendingChipos").GetValue(window);
                var query = (TextBox)MainField("chipoQuery").GetValue(window);
                var summary = (Label)MainField("chipoSummary").GetValue(window);
                var scanner = (Dictionary<string, ScannedChipo>)MainField("scannerProgress").GetValue(window);
                Func<ChipoSpecies[]> displayed = () => (ChipoSpecies[])MainField("chipoView").GetValue(window);
                atlas.SetMap(valley, CancellationToken.None);
                MainField("chipoCatalog").SetValue(window, catalog);
                MainField("chipoAreaRoster").SetValue(window, roster);
                MainField("currentMap").SetValue(window, valley);
                MainField("points").SetValue(window, data.Points);
                type.GetMethod("SetEncounterAreas", flags).Invoke(window, new object[] { data.Areas });
                type.GetMethod("SelectSection", flags).Invoke(window, new[] { Enum.Parse(MainField("section").FieldType, "Chipo") });
                type.GetMethod("RefreshChipoList", flags).Invoke(window, null);
                Require(picker.SelectedItem.Equals("跟随所在子区") && summary.Text.Contains("等待定位到子区") &&
                    displayed().Length > 25, "自动子区尚未定位时应保留整图浏览并提示等待");
                MainField("chosenChipo").SetValue(window, catalog.Single(species => species.Id == "500220"));
                type.GetMethod("UpdateChipoSpawns", flags).Invoke(window, null);
                Require(summary.Text.Contains(valley.Name) && summary.Text.Contains("等待定位到子区"),
                    "等待定位时选中卡片后，应继续提示指引暂按大区显示");
                MainField("chosenChipo").SetValue(window, null);

                WikiPoint example = data.Points.First(point => point.ChipoIds.Contains("500220") &&
                    ExplorationArea.AtPosition(data.Areas, point.Location, null) == woods);
                atlas.Fix(example.Location, 2.273, true);
                MiniFrame frame = FromRaster(TestRaster(), new PointF(340, 390), 2.273, 0, AppClock.Now);
                MainField("latest").SetValue(window, frame);
                MainField("lastSuccessfulCapture").SetValue(window, frame.Tick);
                type.GetMethod("UpdateMapGuide", flags).Invoke(window, null);
                Require(displayed().Length == 25 && summary.Text.Contains(woods.Name),
                    "定位后应自动打开与游戏截图一致的倚风林地名单");

                scanner["500220"] = new ScannedChipo("remaining", "剩余 1 次", 1);
                pending.Checked = true;
                Require(displayed().Length == 1 && displayed()[0].Id == "500220", "待补齐应与子区名单叠加");
                pending.Checked = false;
                query.Text = "蒜绒";
                Require(displayed().Length == 1 && displayed()[0].Id == "500896", "名称搜索应与子区名单叠加");
                query.Clear();
                MainField("chosenChipo").SetValue(window, catalog.Single(species => species.Id == "500220"));
                type.GetMethod("UpdateChipoSpawns", flags).Invoke(window, null);
                var starts = (WikiPoint[])MainField("chipoSpawns").GetValue(window);
                Require(starts.Length > 0 && starts.All(point => ExplorationArea.AtPosition(data.Areas, point.Location, null) == woods) &&
                    atlas.GuideTarget != null, "选中吉祥物后，地图指引和可选择点位应限制在当前子区");
                WikiPoint pinned = starts.Last();
                MainField("chosenSpawn").SetValue(window, pinned);
                picker.SelectedItem = "本图全部";
                Require(atlas.GuideTarget == pinned, "切到全图后应保留仍可选择的手选点");
                picker.SelectedItem = woods;
                Require(atlas.GuideTarget == pinned, "切回子区后应保留子区内的手选点");

                picker.SelectedItem = plains;
                Require(atlas.GuideTarget != pinned, "切到别的子区应清除区外手选点");
                query.Text = "苗鸡";
                Require(displayed().Length == 1 && displayed()[0].Id == "500023", "子区搜索不应混入同名的无奖励形态");
                all.Checked = true;
                Require(!picker.Enabled && !nextArea.Enabled && displayed().Length == 2, "全部图鉴应覆盖子区筛选");
                all.Checked = false;
                Require(picker.Enabled && picker.SelectedItem == plains && displayed().Length == 1, "关闭全部图鉴应恢复子区");
                query.Clear();
                type.GetMethod("StepChipoArea", flags).Invoke(window, new object[] { 1 });
                Require(picker.SelectedItem == data.Areas[Array.IndexOf(data.Areas, plains) + 1] && displayed().Length == 11,
                    "右箭头应切换到下一个子区");
                picker.SelectedItem = "本图全部";
                Require(displayed().Length > 25 && ((WikiPoint[])MainField("chipoSpawns").GetValue(window)).Length == 10,
                    "可随时退出子区筛选查看整图名单和点位");
                MainField("chipoAreaRoster").SetValue(window, new Dictionary<int, HashSet<string>>());
                MainField("chosenChipo").SetValue(window, null);
                picker.SelectedItem = woods;
                Require(summary.Text.Contains("地图点位参考") && displayed().Any(species => species.Id == "500120"),
                    "旧资料缺少分区名单时，区内地图点位只能作为参考");

                atlas.SetMap(frlisMap, CancellationToken.None);
                MainField("chipoAreaRoster").SetValue(window, roster);
                MainField("currentMap").SetValue(window, frlisMap);
                MainField("points").SetValue(window, frlis.Points);
                type.GetMethod("SetEncounterAreas", flags).Invoke(window, new object[] { frlis.Areas });
                picker.SelectedItem = frlis.Areas.Single(area => area.Name == "终战之痕");
                Require(displayed().Any(species => species.Id == "500179"), "缺少区内刷新点的竖耳蝠仍属于 Wiki 名单");
                MainField("chosenChipo").SetValue(window, catalog.Single(species => species.Id == "500179"));
                type.GetMethod("UpdateChipoSpawns", flags).Invoke(window, null);
                Require(atlas.GuideTarget == null && summary.Text.Contains("本区暂无核验刷新点"),
                    "缺少区内坐标时不应导航至区外刷新点");
            }
        }

        private static void CheckMapGuides()
        {
            var player = new PointF(100, 100);
            var done = new WikiPoint("done", "已完成", "puzzle", new string[0], new PointF(102, 100));
            var nearby = new WikiPoint("near", "近处", "puzzle", new string[0], new PointF(110, 100));
            var sky = new WikiPoint("sky", "空中点", "umi", new string[0], new PointF(125, 100));
            var kinds = new HashSet<WikiFeature> { WikiFeature.ChipoPuzzle, WikiFeature.Umi };
            var source = new[] { done, nearby, sky };
            Require(MainWindow.NearestEncounter(source, player, kinds, point => point == done, null) == nearby,
                "应跳过已完成点后比较多个勾选类型");
            Require(MainWindow.NearestEncounter(source, player, kinds, point => point == done, point => point == sky) == sky,
                "空中选项应仅查找已标注项");
            kinds.Remove(WikiFeature.Umi);
            Require(MainWindow.NearestEncounter(source, player, kinds, point => point == done, point => point == sky) == null,
                "空中筛选与奇遇类型应同时生效");
            PointF edge = AtlasView.GuideEnd(new PointF(50, 50), new PointF(250, 150), new RectangleF(0, 0, 100, 100));
            Require(edge == new PointF(100, 75), "视口外的目标应把箭头留在边缘且保持方向");
            Require(AtlasView.GuideEnd(new PointF(5, 40), new PointF(-200, 40), new RectangleF(0, 0, 100, 100)) == new PointF(0, 40) &&
                AtlasView.GuideEnd(new PointF(-50, 50), new PointF(250, 50), new RectangleF(0, 0, 100, 100)) == new PointF(100, 50),
                "贴边或拖动地图后仍应显示正确的越界方向");

            string folder = Path.Combine(Path.GetTempPath(), "starbond-map-tools-test-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(folder, "map-tools.json");
            try
            {
                var state = new MapToolState(path);
                state.SetAerial("tc-100000", sky.Id, true);
                state.SetCaught("500023", 0);
                state.SetCaught("500297", 3);
                state.SetLevels(47, 12);
                state.SetScannerPath(Path.Combine(folder, ScannerProgress.DatabaseName));
                var reopened = new MapToolState(path);
                reopened.Load();
                Require(reopened.IsAerial("tc-100000", sky.Id) && !reopened.IsAerial("tc-101000", sky.Id) &&
                    reopened.Caught("500023") == 0 && reopened.Caught("500297") == 3 && !reopened.Caught("500024").HasValue &&
                    reopened.StarLevel == 47 && reopened.HomeLevel == 12 && Path.GetFileName(reopened.ScannerPath) == ScannerProgress.DatabaseName,
                    "重开后必须保留地区、物种、等级、扫描来源和空白进度");
                reopened.SetAerial("tc-100000", sky.Id, false);
                reopened.SetCaught("500023", null);
                state.Load();
                Require(!state.IsAerial("tc-100000", sky.Id) && !state.Caught("500023").HasValue && state.Caught("500297") == 3,
                    "取消标注和恢复扫描记录应互不影响");
            }
            finally { if (File.Exists(path)) File.Delete(path); if (Directory.Exists(folder)) Directory.Delete(folder); }
        }

        private static void CheckEncounterAreas()
        {
            var maps = WikiClient.LoadCatalog(CancellationToken.None);
            var valley = maps.Single(map => map.Id == "tc-100000");
            var city = maps.Single(map => map.Id == "tc-101000");
            MapPointSet valleyPoints = WikiClient.LoadMapPoints(valley, CancellationToken.None);
            MapPointSet cityPoints = WikiClient.LoadMapPoints(city, CancellationToken.None);
            ExplorationArea woods = valleyPoints.Areas.Single(area => area.Id == 100001);
            ExplorationArea plain = valleyPoints.Areas.Single(area => area.Id == 100004);
            Require(valleyPoints.Areas.Length == 5 && cityPoints.Areas.Length == 4 &&
                valleyPoints.Points.Count(point => point.AreaId != 0) == 299 && cityPoints.Points.Count(point => point.AreaId != 0) == 319,
                "两张底图应保留同版的子区和奇遇总数");
            WikiPoint[] woodsPoints = valleyPoints.Points.Where(point => point.AreaId == woods.Id).ToArray();
            Require(woods.Name == "倚风林地" && woodsPoints.Count(point => point.Feature == WikiFeature.ChipoPuzzle) == 12 &&
                woodsPoints.Count(point => point.Feature == WikiFeature.ExplorationChallenge) == 22 &&
                woodsPoints.Count(point => point.Feature == WikiFeature.Umi) == 5 && woodsPoints.Count(point => point.Feature == WikiFeature.Astraxiom) == 14,
                "倚风林地的四类总数应与同版记录一致");
            WikiPoint boundaryPoint = valleyPoints.Points.Single(point => point.Id == "worldmap_100.json:3400005");
            Require(boundaryPoint.AreaId == plain.Id && woods.Contains(boundaryPoint.Location), "点位应归入原始子区，不能按边界重新分组");

            string folder = Path.Combine(Path.GetTempPath(), "starbond-areas-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(folder, "progress.json");
            try
            {
                using (var window = new MainWindow(path))
                {
                    var map = new MapDefinition("tc-100000", "测试地图", new Size(2048, 2048), null, null, null, 0, 0);
                    var west = new ExplorationArea(1, "西边", new[] { new PointF(200, 200), new PointF(800, 200), new PointF(800, 800), new PointF(200, 800) });
                    var east = new ExplorationArea(2, "东边", new[] { new PointF(780, 200), new PointF(1380, 200), new PointF(1380, 800), new PointF(780, 800) });
                    var areas = new[] { west, east };
                    var overlap = new PointF(790, 510);
                    Require(ExplorationArea.AtPosition(areas, overlap, null) == null && ExplorationArea.AtPosition(areas, overlap, west) == west &&
                        ExplorationArea.AtPosition(areas, new PointF(820, 510), west) == east,
                        "重叠边界应沿用仍匹配的位置，进入明确的子区后应切区");
                    var done = new WikiPoint("done", "已完成", "puzzle", new[] { "done-alias" }, new PointF(755, 510), WikiFeature.ChipoPuzzle, true, areaId: 1);
                    var hidden = new WikiPoint("hidden", "暂时隐藏", "puzzle", new string[0], new PointF(535, 510), WikiFeature.ChipoPuzzle, true, areaId: 1);
                    var westGoal = new WikiPoint("west-goal", "本区目标", "puzzle", new string[0], new PointF(620, 510), WikiFeature.ChipoPuzzle, true, areaId: 1);
                    var eastGoal = new WikiPoint("east-goal", "邻区目标", "puzzle", new string[0], new PointF(835, 510), WikiFeature.ChipoPuzzle, true, areaId: 2);
                    var book = new WikiPoint("west-book", "西边的书", "book", new string[0], new PointF(680, 650), mapIcon: WikiFeature.Reading);
                    WikiPoint[] points = { done, hidden, westGoal, eastGoal };
                    var atlas = (AtlasView)MainField("atlas").GetValue(window);
                    var progress = (ProgressStore)MainField("progress").GetValue(window);
                    progress.Put(new Encounter(map.Id, "done-alias", "已完成", done.Location, 0, 2.273,
                        new byte[IconTemplate.ByteCount], EncounterStage.Complete));
                    progress.RememberMinimapVisibility(map.Id, new[] { hidden.Id }, new string[0]);
                    atlas.SetMap(map, CancellationToken.None);
                    atlas.Points = points.Concat(new[] { book }).ToArray();
                    atlas.Fix(new PointF(750, 510), 2.273, true);
                    MainField("currentMap").SetValue(window, map);
                    MainField("points").SetValue(window, atlas.Points);
                    MainField("encounterPoints").SetValue(window, points);
                    MainField("referencePoints").SetValue(window, new[] { book });
                    MainField("storeReady").SetValue(window, true);
                    MiniFrame frame = FromRaster(TestRaster(), new PointF(340, 390), 2.273, 0, AppClock.Now);
                    MainField("latest").SetValue(window, frame);
                    MainField("lastSuccessfulCapture").SetValue(window, frame.Tick);
                    const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
                    var type = typeof(MainWindow);
                    type.GetMethod("SetEncounterAreas", flags).Invoke(window, new object[] { areas });
                    type.GetMethod("RefreshEncounterProgress", flags).Invoke(window, null);
                    var section = type.GetNestedType("Section", BindingFlags.NonPublic);
                    type.GetMethod("SelectSection", flags).Invoke(window, new[] { Enum.Parse(section, "Encounter") });
                    FieldInfo guide = typeof(AtlasView).GetField("guideTarget", flags);
                    var picker = (ComboBox)MainField("encounterAreaPicker").GetValue(window);
                    var stats = (Label)MainField("encounterAreaProgress").GetValue(window);
                    var filters = (EncounterFilterTile[])MainField("encounterKinds").GetValue(window);
                    var hint = (Label)MainField("encounterHint").GetValue(window);
                    Require(picker.SelectedIndex == 0 && guide.GetValue(atlas) == westGoal && stats.Text.Contains("西边") && filters[0].CountText == "1/3",
                        "所在子区应排除已完成和邻区点；旧隐藏记录不计为完成");
                    Require(filters.Length == 6 && filters.All(tile => tile.Parent == filters[0].Parent && tile.AccessibleName == tile.Text) &&
                        filters.Single(tile => (WikiFeature)tile.Tag == WikiFeature.Reading).CountText == "0/1" &&
                        filters.Single(tile => (WikiFeature)tile.Tag == WikiFeature.FixedChest).CountText == "0/0",
                        "六张卡片共用交互和统计，未勾选的参考卡也应显示当前范围实际数量");
                    type.GetMethod("PickMap", flags).Invoke(window, new object[] { westGoal.Location });
                    Require(atlas.Selected == westGoal && ((Label)MainField("encounterHint").GetValue(window)).Text.Contains(westGoal.Name),
                        "开启最近指引时仍应显示手动选择的点名");
                    var eastRecord = new Encounter(map.Id, "east-record", "邻区登记", eastGoal.Location, 0, 2.273,
                        new byte[IconTemplate.ByteCount], EncounterStage.Registered);
                    progress.Put(eastRecord);
                    type.GetMethod("RefreshEncounterProgress", flags).Invoke(window, null);
                    Require(atlas.Selected == westGoal && !atlas.ShowsLocalEncounter(eastRecord), "邻区添加记录不能清除本区原选择或显示在本区");
                    picker.SelectedItem = east;
                    Require(guide.GetValue(atlas) == eastGoal && stats.Text.Contains("东边") && filters[0].CountText == "0/1" &&
                        atlas.Selected == null && atlas.ShowsLocalEncounter(eastRecord),
                        "手选子区后应同时切换地图点位、指引和统计，并清空旧区选择");
                    picker.SelectedIndex = 0;
                    atlas.Fix(new PointF(820, 510), 2.273, true);
                    type.GetMethod("UpdateMapGuide", flags).Invoke(window, null);
                    Require(guide.GetValue(atlas) == eastGoal && stats.Text.Contains("东边"), "跨区移动后应自动更新指引和进度");
                    atlas.Fix(new PointF(750, 510), 2.273, true);
                    type.GetMethod("UpdateMapGuide", flags).Invoke(window, null);
                    type.GetMethod("SelectSection", flags).Invoke(window, new[] { Enum.Parse(section, "Map") });
                    atlas.Fix(new PointF(820, 510), 2.273, true);
                    type.GetMethod("UpdateMapGuide", flags).Invoke(window, null);
                    atlas.Fix(overlap, 2.273, true);
                    type.GetMethod("SelectSection", flags).Invoke(window, new[] { Enum.Parse(section, "Encounter") });
                    Require(guide.GetValue(atlas) == eastGoal, "在其他页跨区后应保留最新的连续定位归属");
                    type.GetMethod("LoseFix", flags).Invoke(window, new object[] { "测试中断" });
                    atlas.Fix(overlap, 2.273, true);
                    type.GetMethod("UpdateMapGuide", flags).Invoke(window, null);
                    Require(guide.GetValue(atlas) == null && stats.Text.Contains("暂无唯一子区") && atlas.PointShown(westGoal) &&
                        atlas.PointShown(eastGoal) && atlas.ShowsLocalEncounter(eastRecord) && filters.All(tile => tile.CountText == "—"),
                        "失去定位后交界处应暂停指引，标记未知数量并保留全图浏览");

                    picker.SelectedItem = west;
                    filters[0].Checked = false;
                    Require(guide.GetValue(atlas) == null && hint.Text.Contains("没有所选类型") && filters[0].CountText == "1/3",
                        "所选分类没有点位时应解释范围，仍显示已知的各类数量");
                    filters[0].Checked = true;
                    progress.Put(new Encounter(map.Id, westGoal.Id, westGoal.Name, westGoal.Location, 0, 1, null, EncounterStage.Complete).CompleteManually());
                    type.GetMethod("RefreshEncounterProgress", flags).Invoke(window, null);
                    Require(guide.GetValue(atlas) == hidden && filters[0].CountText == "2/3",
                        "只剩带旧隐藏记录的未完成点时应继续自动指引");
                    type.GetMethod("PickMap", flags).Invoke(window, new object[] { hidden.Location });
                    Require(atlas.Selected == hidden && ((Button)MainField("completeOnMap").GetValue(window)).Enabled,
                        "旧隐藏记录的点位可以手选及标记完成");
                    progress.Put(new Encounter(map.Id, hidden.Id, hidden.Name, hidden.Location, 0, 1, null, EncounterStage.Complete).CompleteManually());
                    type.GetMethod("RefreshEncounterProgress", flags).Invoke(window, null);
                    Require(hint.Text.Contains("均已完成") && filters[0].CountText == "3/3", "已完成数量等于总量时应明确提示完成");

                    var books = filters.Single(tile => (WikiFeature)tile.Tag == WikiFeature.Reading);
                    books.Checked = true;
                    type.GetMethod("PickMap", flags).Invoke(window, new object[] { book.Location });
                    Require(atlas.Selected == book && guide.GetValue(atlas) == book && books.CountText == "0/1",
                        "手选子区后参考点应与该区的可见性、指引和统计一致");
                    picker.SelectedItem = east;
                    Require(atlas.Selected == null && guide.GetValue(atlas) == eastGoal && books.CountText == "0/0",
                        "手选点离开所选范围后应清除，其他可见目标仍可继续指引");
                }
            }
            finally { if (File.Exists(path)) File.Delete(path); if (Directory.Exists(folder)) Directory.Delete(folder); }
        }

        private static void CheckInformation()
        {
            Require(ScreenText.FindBadgeLevel(new[] { "Ｌｖ． ２２", "?" }, true) == 22 &&
                ScreenText.FindBadgeLevel(new[] { "L 22" }, true) == 22 && ScreenText.FindBadgeLevel(new[] { "3 9" }, false) == 39,
                "应兼容菜单和家园徽章的真实识别样式");
            Require(ScreenText.FindBadgeLevel(new[] { "Lv.21/99", "升至星识等级40解锁", "39" }, true) == null &&
                ScreenText.FindBadgeLevel(new[] { "L24", "Lv.42" }, true) == null &&
                ScreenText.FindBadgeLevel(new[] { "UID:39" }, false) == null,
                "不要把窗口中的其他数字或不唯一结果当等级");
            Require(ScreenText.MatchTrackedObjective("圆月破碎之时", new[] { "圆 月 破 碎 之 时", "9 星 识 等 级 需 达 到 25 级 v" }) ==
                "星识等级需达到25级" && ScreenText.MatchTrackedObjective("稚嫩的羽翼", new[] { "稚 嫩 的 羽 翼", "米蒂的成人礼" }) == null,
                "只有匹配主线标题后的明确目标才能补入结果");
            string folder = Path.Combine(Path.GetTempPath(), "starbond-account-test-" + Guid.NewGuid().ToString("N"));
            string dataPath = Path.Combine(folder, "map-tools.json");
            try
            {
                var state = new MapToolState(dataPath);
                state.SetLevels(22, 39);
                var latest = new MainStoryProgress("圆月破碎之时", "星识等级需达到25级");
                state.UpdateAccount(23, null, latest);
                state.UpdateAccount(null, null, new MainStoryProgress(latest.Title, null));
                string oldScanner = Path.Combine(folder, ScannerProgress.DatabaseName);
                state.SetScannerPath(oldScanner);
                string fresh = state.NewScannerPath();
                Require(fresh != state.NewScannerPath() && fresh != oldScanner,
                    "每轮图鉴扫描须使用独立档案");
                var restored = new MapToolState(dataPath);
                restored.Load();
                Require(restored.StarLevel == 23 && restored.HomeLevel == 39 && restored.MainStory.Title == latest.Title &&
                    restored.MainStory.Objective == latest.Objective && restored.ScannerPath == oldScanner,
                    "保存账号信息与选择扫描器数据库应互不覆盖");

                using (var window = new MainWindow(Path.Combine(folder, "progress.json")))
                {
                    Type main = typeof(MainWindow);
                    const BindingFlags instance = BindingFlags.Instance | BindingFlags.NonPublic;
                    var section = main.GetNestedType("Section", BindingFlags.NonPublic);
                    window.Size = new Size(500, 430);
                    var handle = window.Handle;
                    main.GetMethod("LoadMapTools", instance).Invoke(window, null);
                    main.GetMethod("SelectSection", instance).Invoke(window, new[] { Enum.Parse(section, "Information") });
                    main.GetMethod("ShowLayout", instance).Invoke(window, new object[] { Rectangle.Empty });
                    main.GetMethod("ShowInformation", instance).Invoke(window, null);
                    var report = (TextBox)MainField("informationText").GetValue(window);
                    var read = (Button)MainField("readInformation").GetValue(window);
                    var scan = (Button)MainField("rescanCatalog").GetValue(window);
                    var stars = (Label)MainField("starLevel").GetValue(window);
                    var home = (Label)MainField("homeLevel").GetValue(window);
                    Require(report.Text.Contains("星识 23 级") && report.Text.Contains("家园 39 级") && report.Text.Contains(latest.Objective) &&
                        report.Height >= window.Font.Height * 4 && stars.Text == "23" && home.Text == "39", "应显示持久化的账号信息和独立等级卡");
                    Require(read.Text == "自动读取" && scan.Text == "重新扫描图鉴" && read.Bounds.Right <= scan.Bounds.Left &&
                        !(bool)MainField("captureEnabled").GetValue(window), "两个独立入口不应重叠或启动地图定位");
                }
            }
            finally { if (File.Exists(dataPath)) File.Delete(dataPath); if (Directory.Exists(folder)) Directory.Delete(folder); }
        }

        private static void CheckNativeCatalog()
        {
            Require(ScreenText.ParseCatalogFilterCount(new[] { " ０ / １ " }) == false &&
                ScreenText.ParseCatalogFilterCount(new[] { "主 元 素 属 性 1 / 1" }) == true &&
                !ScreenText.ParseCatalogFilterCount(new[] { "主 元 素 属 性 00" }).HasValue &&
                !ScreenText.ParseCatalogFilterCount(new[] { "0/1", "1/1" }).HasValue,
                "图鉴筛选只接收明确的未选或已选状态，不能把误读当作清除");
            using (var filter = new Bitmap(1920, 1080))
            using (var paint = Graphics.FromImage(filter))
            using (var unselected = new SolidBrush(Color.FromArgb(200, 200, 200)))
            using (var chosen = new SolidBrush(Color.FromArgb(78, 106, 136)))
            {
                paint.Clear(Color.FromArgb(48, 48, 48));
                paint.FillRectangle(Brushes.WhiteSmoke, 209, 230, 1495, 646);
                paint.FillRectangle(Brushes.Black, 1024, 850, 242, 50);
                paint.FillRectangle(Brushes.Black, 1286, 850, 299, 50);
                for (int row = 0; row < 5; row++)
                {
                    int y = 385 + row * 65;
                    paint.FillEllipse(unselected, 927 - 15, y - 15, 30, 30);
                    if (row < 4) paint.FillEllipse(unselected, 1430 - 15, y - 15, 30, 30);
                }
                bool visibleSelection;
                Require(ScreenText.ReadCatalogFilterOptions(filter, out visibleSelection) == false && !visibleSelection,
                    "应能通过完整的九个圆形选项读到筛选为空");
                paint.FillRectangle(chosen, 976, 491, 480, 48);
                Require(ScreenText.ReadCatalogFilterOptions(filter, out visibleSelection) == true && visibleSelection,
                    "确认筛选状态时应区分已选和未选的选项");
                paint.FillRectangle(Brushes.Black, 922, 446, 11, 12);
                Require(!ScreenText.ReadCatalogFilterOptions(filter, out visibleSelection).HasValue && visibleSelection &&
                    !ScreenText.ConfirmCatalogFilterState(null, visibleSelection, false, false).HasValue &&
                    !ScreenText.ConfirmCatalogFilterState(false, false, null, true).HasValue,
                    "选项读不全或文字和画面矛盾时不能确认清除");
                paint.Clear(Color.FromArgb(48, 48, 48));
                Require(!ScreenText.ReadCatalogFilterOptions(filter, out visibleSelection).HasValue && !visibleSelection,
                    "其他画面不应被当成图鉴筛选");
            }
            Require(ScreenText.ParseCatalogNumber("NO.7 河狸仔") == "7" &&
                ScreenText.ParseCatalogNumber("N O. 1 1 A") == "11A" &&
                ScreenText.ParseCatalogNumber("Lv.22") == null, "只能读出带图鉴编号标记的数值");
            Require(ScreenText.IsRailPaper(Color.FromArgb(252, 248, 244)) &&
                !ScreenText.IsRailPaper(Color.FromArgb(230, 237, 223)), "卡带应识别缩放后变亮的纸边，并排除其浅绿色背景");
            Require(ScreenText.ParseCatalogRemaining(new[] { "还 可 获 取 4 次 数 奖 励" }) == 4 &&
                !ScreenText.ParseCatalogRemaining(new[] { "下一等级 10/20", "累计释放技能5次" }).HasValue &&
                !ScreenText.ParseCatalogRemaining(new[] { "不可获得5次星结奖励" }).HasValue,
                "奖励次数要与已识别的奖励文案相符");
            Require(ScreenText.ParseCatalogRewardBadge(new[] { "还 可 莰 以 4 次 数 奖 0" }) == 4 &&
                !ScreenText.ParseCatalogRewardBadge(new[] { "还可获取3次奖励", "还可获取4次数奖" }).HasValue &&
                !ScreenText.ParseCatalogRewardBadge(new[] { "还可以5次交易", "还可获取6次数奖励" }).HasValue,
                "小窗奖励条只应接收有匹配上下文且无歧义的奖励次数");
            Require(MainWindow.CatalogRetryScrollNotches(208, 214, 27, 0) == -240 &&
                MainWindow.CatalogRetryScrollNotches(92, 98, 100, -12) == 6 &&
                MainWindow.CatalogRetryScrollNotches(15, 21, 18, -4) == 4 &&
                MainWindow.CatalogRetryScrollNotches(15, 21, 18, 4) == -4,
                "图鉴补读应按目标方向分批滚动，越过目标后减小步长，识别不到中间位置时小幅换位");
            var desktop = new Rectangle(-2560, -180, 5760, 1620);
            foreach (Point target in new[] { desktop.Location, new Point(1381, 977), new Point(3199, 1439) })
            {
                Point absolute = GameWindow.AccountMousePosition(target, desktop);
                Require(((long)absolute.X * desktop.Width >> 16) + desktop.X == target.X &&
                    ((long)absolute.Y * desktop.Height >> 16) + desktop.Y == target.Y,
                    "虚拟桌面负原点和边缘都要映射到实际像素");
            }

            ChipoSpecies[] catalog = WikiClient.LoadChipoCatalog(CancellationToken.None);
            ChipoSpecies remaining = catalog.First(entry => entry.RewardGoal > 0);
            ChipoSpecies silhouette = catalog.First(entry => entry.Number.EndsWith("A", StringComparison.Ordinal));
            var records = new Dictionary<string, ScannedChipo>
            {
                { remaining.Id, ScannerProgress.Create(remaining, "remaining", 4) },
                { silhouette.Id, ScannerProgress.Create(silhouette, "undiscovered", null) }
            };
            string path = Path.Combine(Path.GetTempPath(), "starbond-native-" + Guid.NewGuid().ToString("N") + ".sqlite3");
            try
            {
                ScannerProgress.WriteNew(path, catalog, records);
                var result = ScannerProgress.Read(path, catalog);
                Require(result.Count == 2 && result[remaining.Id].Remaining == 4 &&
                    result[silhouette.Id].Status == "undiscovered" && !result[silhouette.Id].Remaining.HasValue,
                    "重新打开内置存档后应读到星结次数和剪影");
                bool refused = false;
                try { ScannerProgress.WriteNew(path, catalog, new Dictionary<string, ScannedChipo>()); }
                catch (IOException) { refused = true; }
                Require(refused && ScannerProgress.Read(path, catalog).Count == 2, "本轮存档不能覆盖上次扫描数据");
            }
            finally { if (File.Exists(path)) File.Delete(path); }
        }

        private static void CheckWindowPair()
        {
            var pair = new WindowMinimizeLink();
            Require(pair.Observe(false, false, 10).Target == PairedWindow.None, "已经一致时不应发起窗口操作");
            WindowMinimizeLink.Change change = pair.Observe(false, true, 100);
            Require(change.Target == PairedWindow.Map && change.Minimized, "游戏最小化时应收起外置地图");
            Require(pair.Observe(false, true, 1800).Target == PairedWindow.None && pair.Delayed(1800), "未确认的请求应等待，不重复发送或切换控制方");
            Require(pair.Observe(true, true, 1850).Target == PairedWindow.None && !pair.Pending, "两个窗口都缩小后应确认同步完成");
            change = pair.Observe(true, false, 2000);
            Require(change.Target == PairedWindow.Map && !change.Minimized, "从任务栏恢复游戏时外置地图也应恢复");
            Require(pair.Observe(false, false, 2050).Target == PairedWindow.None && !pair.Pending, "双窗口恢复后不应产生反馈循环");

            change = pair.Observe(true, false, 2100);
            Require(change.Target == PairedWindow.Game && change.Minimized, "地图最小化时也应收起游戏");
            pair.Observe(true, true, 2150);
            change = pair.Observe(false, true, 2200);
            Require(change.Target == PairedWindow.Game && !change.Minimized, "从地图任务栏恢复时也应恢复游戏");
            pair.Observe(false, false, 2250);

            change = pair.Observe(true, false, 2300);
            Require(change.Target == PairedWindow.Game && change.Minimized, "第二次收起仍应正常同步");
            Require(pair.Observe(false, false, 2350).Target == PairedWindow.None && pair.Pending, "用户快速恢复时应等待旧异步请求确认");
            change = pair.Observe(false, true, 2400);
            Require(change.Target == PairedWindow.Game && !change.Minimized, "迟到的收起应被反转到用户最新选择");
            pair.Failed(2400);
            Require(pair.Observe(false, true, 2700).Target == PairedWindow.None, "失败的请求应退避重试");
            change = pair.Observe(false, true, 2910);
            Require(change.Target == PairedWindow.Game && !change.Minimized, "重试应跟随用户最新选择，而不是把另一个窗口的滞后状态传回来");
            pair.Reset();
            Require(pair.Observe(false, false, 3000).Target == PairedWindow.None && !pair.Pending, "连接关闭时应清除未完成的同步");
        }

        private static void CheckLayout()
        {
            Rectangle result;
            string error;
            Require(GameWindow.TryLayout(new Rectangle(-2560, -100, 2560, 1440), new Size(18, 47), out result, out error) &&
                result == new Rectangle(-1938, 213, 1938, 1127), "负坐标显示器的停靠区与底部、右侧未对齐");
            Require(GameWindow.TryLayout(new Rectangle(0, 0, 1920, 1080), new Size(18, 47), out result, out error) &&
                result == new Rectangle(510, 250, 1410, 830), "较小窗口应缩放游戏并留出上方操作空间");
            Require(GameWindow.TryLayout(new Rectangle(0, 0, 2560, 1440), new Size(18, 47), out result, out error, 300) &&
                result.Top >= 300 && result.Right == 2560 && result.Bottom == 1440, "寻找奇波时应为上方操作栏留足空间");
            Require(!GameWindow.TryLayout(new Rectangle(0, 0, 1100, 720), new Size(18, 47), out result, out error) && error.Contains("1100×720"), "空间不足应报告实际可用尺寸");
            var scaledClient = new Rectangle(-1500, 200, 960, 540);
            Require(GameWindow.AccountScreenPoint(scaledClient, new Point(1412, 940)) == new Point(-794, 670) &&
                scaledClient.Contains(GameWindow.AccountScreenPoint(scaledClient, new Point(1919, 1079))),
                "半尺寸游戏的按钮和末端坐标应正确映射到负坐标显示器");
            var map = new MapDefinition("id", "name", new Size(8192, 8192), null, null, null, 4, 8);
            Require(map.TileX(4095.9, 7) == -1 && map.TileY(4096, 7) == 0 && map.TileY(0, 4) == -2 && map.TileX(8191, 4) == 1 &&
                MapDefinition.UnitsPerTile(8) == 128, "区域瓦片负索引、中心或缩放不符");
            using (var atlas = new AtlasView())
            {
                var far = new WikiPoint("far", "远处", "teleport", new[] { "far" }, new PointF(6700, 6100));
                atlas.SetMap(map, CancellationToken.None);
                atlas.Player = new PointF(100, 100);
                atlas.Points = new[] { far };
                Require(atlas.NearestPoint(far.Location) == far, "移除外置地图遮罩后应能选择远处点位");
                atlas.Completed.Add("far");
                Require(atlas.NearestPoint(far.Location) == null, "已完成的点位应继续隐藏");
            }

            using (var window = new MainWindow(Path.Combine(Path.GetTempPath(), "test-placeholder-unused.json")))
            {
                var workArea = new Rectangle(0, 0, 2560, 1392);
                window.Bounds = MainWindow.InitialBounds(workArea);
                IntPtr handle = window.Handle;
                Rectangle outer = window.Bounds;
                Rectangle client = window.RectangleToScreen(window.ClientRectangle);
                Require(window.WindowState == FormWindowState.Normal && window.FormBorderStyle == FormBorderStyle.Sizable &&
                    workArea.Contains(outer) && outer.Top > workArea.Top && outer.Bottom < workArea.Bottom && client.Top > outer.Top,
                    "主窗口应为留有标准标题栏和工作区边距的普通窗口");
                Require(GameWindow.TryLayout(client, new Size(18, 47), out result, out error) && result.Top - client.Top >= 145,
                    "目标显示器应留有右上状态和操作区");
                MethodInfo showLayout = typeof(MainWindow).GetMethod("ShowLayout", BindingFlags.Instance | BindingFlags.NonPublic);
                showLayout.Invoke(window, new object[] { result });
                Control atlas = (Control)MainField("atlas").GetValue(window);
                Control panel = (Control)MainField("operations").GetValue(window);
                Control status = (Control)MainField("statusStrip").GetValue(window);
                Control actions = (Control)MainField("tools").GetValue(window);
                Control surface = (Control)MainField("mapSurface").GetValue(window);
                Require(surface.Top > 0 && surface.Height > 0 && atlas.Bounds == surface.ClientRectangle &&
                    panel.Bottom == result.Top - client.Top &&
                    status.Height > 0 && actions.Top >= status.Bottom,
                    "左右下区应齐平，右上状态和操作位于独立两行");
                IntPtr region = CreateRectRgn(0, 0, 0, 0);
                try
                {
                    Require(GetWindowRgn(handle, region) == 0, "停靠时应保留矩形原生框，游戏通过窗口层级显示");
                    showLayout.Invoke(window, new object[] { Rectangle.Empty });
                    Require(GetWindowRgn(handle, region) == 0, "取消停靠时应保留矩形原生框");
                    var bay = (Label)MainField("gameBay").GetValue(window);
                    Require(bay.Top == panel.Bottom && bay.Left == panel.Left && bay.Height > 0 && bay.Text.Contains("连接游戏") &&
                        Math.Abs(bay.Height - bay.Width * 9 / 16.0) < 1,
                        "停靠不可用时，大窗口应保留右下游戏位和连接提示");
                    Rectangle shortDock = result;
                    shortDock.Y = client.Top + window.Font.Height + 76;
                    showLayout.Invoke(window, new object[] { shortDock });
                    Require(panel.Left == shortDock.Left - client.Left && panel.Bottom == shortDock.Top - client.Top &&
                        GetWindowRgn(handle, region) == 0, "较矮的停靠空间仍应使用右上工具区并保留原生框");
                    var select = typeof(MainWindow).GetMethod("SelectSection", BindingFlags.Instance | BindingFlags.NonPublic);
                    select.Invoke(window, new[] { Enum.Parse(MainField("section").FieldType, "Encounter") });
                    MainField("expandedMap").SetValue(window, true);
                    showLayout.Invoke(window, new object[] { Rectangle.Empty });
                    Require(atlas.Width >= window.ClientSize.Width - 1 && panel.Width == window.ClientSize.Width &&
                        GetWindowRgn(handle, region) == 0, "展开地图应使用完整客户区宽度，无游戏停靠遮挡");
                    MainField("expandedMap").SetValue(window, false);
                    showLayout.Invoke(window, new object[] { result });
                    Require(GetWindowRgn(handle, region) == 0 && atlas.Width < window.ClientSize.Width,
                        "返回并排应恢复原来的游戏位置与地图栏");
                }
                finally { DeleteObject(region); }
            }
        }

        private static void CheckMapVisibility()
        {
            using (var window = new MainWindow(Path.Combine(Path.GetTempPath(), "test-placeholder-unused.json")))
            {
                const BindingFlags instance = BindingFlags.Instance | BindingFlags.NonPublic;
                var atlas = (AtlasView)MainField("atlas").GetValue(window);
                var surface = (Control)MainField("mapSurface").GetValue(window);
                var expand = (Button)MainField("expandMap").GetValue(window);
                MethodInfo select = typeof(MainWindow).GetMethod("SelectSection", instance);
                MethodInfo getState = typeof(Control).GetMethod("GetState", instance);
                // 检查控件自身的显示设置，无需启动会连接游戏的主窗口。
                Func<Control, bool> shown = control => (bool)getState.Invoke(control, new object[] { 2 });
                Action<string> choose = name => select.Invoke(window, new[] { Enum.Parse(MainField("section").FieldType, name) });

                Require(shown(surface) && surface.BackColor == Theme.PaleTeal && !shown(atlas) && !shown(expand),
                    "启动应保留淡青色底面，隐藏地图视图和展开按钮");
                choose("Locate");
                Require(!shown(atlas), "定位时保持地图底色");
                MainField("calibrationFrame").SetValue(window, FromRaster(TestRaster(), new PointF(340, 390), 2.273, 0, AppClock.Now));
                typeof(MainWindow).GetMethod("ShowPicks", instance).Invoke(window, null);
                Require(shown(atlas) && !shown(expand), "手动校准时临时显示地图供选点");
                typeof(MainWindow).GetMethod("CancelChoice", instance).Invoke(window, null);
                Require(!shown(atlas), "取消校准后恢复底色");
                choose("Encounter");
                Require(shown(atlas) && shown(expand), "寻找奇遇应显示地图");
                choose("Chipo");
                Require(shown(atlas) && shown(expand), "寻找奇波应显示地图");

                MainField("expandedMap").SetValue(window, true);
                expand.Text = "返回并排";
                choose("Map");
                Require(!shown(atlas) && !shown(expand) && !(bool)MainField("expandedMap").GetValue(window) &&
                    expand.Text == "展开地图", "离开寻找功能后应隐藏地图并恢复并排布局");
                var reading = (CheckBox)MainField("showReading").GetValue(window);
                var chests = (CheckBox)MainField("showFixedChests").GetValue(window);
                reading.Checked = true;
                Require(shown(atlas) && atlas.ShowReading && !atlas.ShowFixedChests, "勾选阅读物应在地图页显示地图");
                chests.Checked = true;
                reading.Checked = false;
                Require(shown(atlas) && !atlas.ShowReading && atlas.ShowFixedChests, "两类图层应可独立开关");
                choose("Encounter");
                Require(shown(atlas) && atlas.ShowFixedChests, "寻找奇遇和地图页应共用固定宝箱勾选状态");
                choose("Map");
                Require(shown(atlas) && atlas.ShowFixedChests, "返回地图页应保留勾选");
                chests.Checked = false;
                Require(!shown(atlas), "关闭最后一个图层后应恢复地图底色");
                choose("Information");
                Require(!shown(atlas), "账号信息页应保持地图底色");
            }
        }

        [DllImport("gdi32.dll")] private static extern IntPtr CreateRectRgn(int left, int top, int right, int bottom);
        [DllImport("gdi32.dll")] private static extern bool DeleteObject(IntPtr value);
        [DllImport("user32.dll")] private static extern int GetWindowRgn(IntPtr window, IntPtr region);

        private static GrayRaster TestRaster()
        {
            const int width = 1024, height = 900;
            var rng = new Random(302270);
            double[,] large = Noise(rng), medium = Noise(rng), fine = Noise(rng);
            var bytes = new byte[width * height];
            for (int y = 0; y < height; y++)
                for (int x = 0; x < width; x++)
                {
                    double v = 24 + 68 * Interpolate(large, x / 61.0, y / 61.0) + 95 * Interpolate(medium, x / 24.0, y / 24.0) +
                        40 * Interpolate(fine, x / 16.0, y / 16.0);
                    bytes[y * width + x] = (byte)v;
                }
            return new GrayRaster(width, height, 1, bytes);
        }

        private static double[,] Noise(Random rng)
        {
            var noise = new double[67, 67];
            for (int i = 0; i < 67; i++) for (int j = 0; j < 67; j++) noise[i, j] = rng.NextDouble();
            return noise;
        }

        private static double Interpolate(double[,] grid, double x, double y)
        {
            int i = (int)x, j = (int)y;
            double a = x - i, b = y - j;
            return (1 - b) * ((1 - a) * grid[i, j] + a * grid[i + 1, j]) + b * ((1 - a) * grid[i, j + 1] + a * grid[i + 1, j + 1]);
        }

        private static MiniFrame FromRaster(GrayRaster reference, PointF center, double scale, double angle, long time)
        {
            Similarity transform = Similarity.At(scale, angle, MiniFrame.Center, center);
            var color = new byte[MiniFrame.Size * MiniFrame.Size * 3];
            for (int y = 0; y < MiniFrame.Size; y++)
                for (int x = 0; x < MiniFrame.Size; x++)
                {
                    PointF p = transform.Apply(new PointF(x, y));
                    if (p.X < 0 || p.Y < 0 || p.X >= reference.Width - 1 || p.Y >= reference.Height - 1) continue;
                    var value = (byte)reference.Sample(p.X, p.Y);
                    int i = (y * MiniFrame.Size + x) * 3;
                    color[i] = color[i + 1] = color[i + 2] = value;
                }
            return new MiniFrame(color, time);
        }

        private static void Require(bool condition, string message) { if (!condition) throw new InvalidOperationException(message); }
    }
}

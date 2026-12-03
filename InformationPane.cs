using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace StarbondMap
{
    internal sealed partial class MainWindow
    {
        private const int PageWait = 5500, HomeLoadWait = 35000, TransitionWait = 650;
        private static readonly Point CloseGamePage = new Point(1868, 45);
        private static readonly Regex NativeCatalogName = new Regex(@"^星结扫描-[0-9]{8}-[0-9]{6}-[a-f0-9]{32}\.sqlite3$",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
        private readonly Panel informationPane = new Panel();
        private readonly Button stopInformation = Button("结束操作"), confirmInformation = Button("核对等级"),
            viewTaskImage = Button("查看主线原图"), supplementInformation = Button("补扫漏项");
        private readonly TextBox informationText = new TextBox { ReadOnly = true, Multiline = true,
            ScrollBars = ScrollBars.Vertical, Dock = DockStyle.Fill, AccessibleName = "账号信息和图鉴扫描状态" };
        private CancellationTokenSource accountRun;
        private CatalogScanRun activeScanner;
        private CatalogSupplement recentCatalogSupplement;
        private int catalogArchiveRevision;
        private string informationStatus, scanStatus, catalogRunFailure;
        private Task<bool> recognitionSetup;
        private bool AccountActionRunning { get { return accountRun != null; } }
        private bool CanSupplementCatalog
        {
            get
            {
                return mapToolsReady && !AccountActionRunning && !scannerReading && !mapTools.HistoricalScannerSelected &&
                    (recentCatalogSupplement != null || HasLoadedCatalogSupplement);
            }
        }

        private bool HasLoadedCatalogSupplement
        {
            get
            {
                return scannerProblem == null && mapTools.ScannerIsCurrentRun && mapTools.ScannerPath != null &&
                    string.Equals(mapTools.ScannerPath, scannerLoadedPath, StringComparison.OrdinalIgnoreCase) &&
                    chipoCatalog != null && scannerProgress.Count > 0 && scannerProgress.Count < chipoCatalog.Length;
            }
        }

        private sealed class CatalogSupplement
        {
            internal readonly string Path, Account;
            internal readonly bool VerifiedBase;
            internal readonly Dictionary<string, ScannedChipo> Previous;

            internal CatalogSupplement(string path, string account, bool verifiedBase, IDictionary<string, ScannedChipo> previous)
            {
                Path = path;
                Account = account;
                VerifiedBase = verifiedBase;
                Previous = new Dictionary<string, ScannedChipo>(previous, StringComparer.Ordinal);
            }
        }

        internal static string LatestNativeCatalogArchive(string folder)
        {
            return Directory.Exists(folder) ? Directory.EnumerateFiles(folder, "星结扫描-*.sqlite3")
                .Select(file => new FileInfo(file)).Where(file => NativeCatalogName.IsMatch(file.Name))
                .OrderByDescending(file => file.Name.Substring(0, 20), StringComparer.Ordinal)
                .ThenByDescending(file => file.LastWriteTimeUtc).ThenByDescending(file => file.Name, StringComparer.Ordinal)
                .Select(file => file.FullName).FirstOrDefault() : null;
        }

        private async void LoadRecentCatalogSupplement()
        {
            int revision = catalogArchiveRevision;
            string selected = mapTools.ScannerPath, account = mapTools.ScannerAccount;
            try
            {
                CatalogSupplement recent = await Task.Run(() =>
                {
                    string path = LatestNativeCatalogArchive(mapTools.ScannerArchiveFolder);
                    if (path == null || !RuntimeSetup.HasScanStorage()) return null;
                    ChipoSpecies[] catalog = WikiClient.LoadChipoCatalog(CancellationToken.None);
                    var records = ScannerProgress.Read(path, catalog);
                    if (records.Count == 0 || records.Count >= catalog.Length) return null;
                    bool verified = account != null && string.Equals(path, selected, StringComparison.OrdinalIgnoreCase);
                    return new CatalogSupplement(path, verified ? account : null, verified, records);
                });
                if (!closing && revision == catalogArchiveRevision)
                {
                    recentCatalogSupplement = recent;
                    UpdateAccountButtons();
                }
            }
            catch (Exception error) { Trace.TraceWarning("无法读取最近图鉴档案。{0}", error.GetBaseException().Message); }
        }

        private CatalogSupplement SelectCatalogSupplement()
        {
            if (recentCatalogSupplement != null &&
                (!HasLoadedCatalogSupplement || mapTools.ScannerAccount == null ||
                    !string.Equals(recentCatalogSupplement.Path, mapTools.ScannerPath, StringComparison.OrdinalIgnoreCase)))
                return recentCatalogSupplement;
            return new CatalogSupplement(mapTools.ScannerPath, mapTools.ScannerAccount, mapTools.ScannerAccount != null, scannerProgress);
        }

        private sealed class CatalogScanRun
        {
            internal readonly string Path;
            internal readonly long Started = AppClock.Now;
            internal readonly Dictionary<string, ScannedChipo> Records = new Dictionary<string, ScannedChipo>(StringComparer.Ordinal);
            internal int? FirstPassCount;
            internal string RetryProblem;
            internal readonly bool IsSupplement;
            internal bool Archived, TailUnconfirmed;

            internal CatalogScanRun(string path, bool isSupplement) { Path = path; IsSupplement = isSupplement; }
        }

        private sealed class AccountSession
        {
            internal readonly GameWindow Game;
            internal readonly Rectangle Client;
            internal readonly CancellationToken Stop;
            internal readonly bool Scanning;
            internal long ObserveAfter { get; private set; }

            internal AccountSession(GameWindow game, Rectangle client, CancellationToken stop, bool scanning)
            {
                Game = game; Client = client; Stop = stop; Scanning = scanning;
            }

            internal async Task Click(Point point, int settle = TransitionWait, int hoverWait = 65)
            {
                await RetryAccountInput(() => Game.ClickAccountMenu(Client, point, hoverWait), Stop);
                ObserveAfter = AppClock.Now + settle;
            }

            internal void Key(Keys key)
            {
                Stop.ThrowIfCancellationRequested();
                Game.SendAccountKey(Client, key);
                ObserveAfter = AppClock.Now + TransitionWait;
            }

            internal async Task ScrollCatalog(int notches)
            {
                int remaining = Math.Abs(notches);
                while (remaining > 0)
                {
                    int group = Math.Min(GameWindow.CatalogWheelGroup, remaining);
                    await RetryAccountInput(() => Game.ScrollAccountCatalog(Client, Math.Sign(notches) * group), Stop);
                    remaining -= group;
                    if (remaining > 0) await Task.Delay(15, Stop);
                }
                ObserveAfter = AppClock.Now + 220;
            }
        }

        internal sealed class ScanAccountEvidence
        {
            private string marker;
            private int samples;
            internal bool Conflicting { get; private set; }

            internal bool Observe(string account)
            {
                if (!MapToolState.IsRewardAccount(account)) { samples = 0; return false; }
                if (marker != null && marker != account) Conflicting = true;
                marker = account;
                return !Conflicting && ++samples >= 3;
            }

            internal static string Match(string before, string after)
            {
                return MapToolState.IsRewardAccount(before) && before == after ? before : null;
            }
        }

        internal static async Task RetryAccountInput(Action input, CancellationToken stop)
        {
            for (int attempt = 0; ; attempt++)
            {
                stop.ThrowIfCancellationRequested();
                try { input(); return; }
                catch (AccountPointOccludedException) { if (attempt >= 3) throw; }
                await Task.Delay(150, stop);
            }
        }

        private sealed class AccountHud
        {
            internal readonly bool AtHome;
            internal readonly int? HomeLevel;
            internal readonly string[] TrackedTasks;

            internal AccountHud(bool home, int? level, string[] tasks)
            {
                AtHome = home; HomeLevel = level; TrackedTasks = tasks;
            }
        }

        private void BuildInformationPane()
        {
            informationPane.Size = new Size(550, 180);
            informationPane.Margin = Padding.Empty;
            informationText.BackColor = Color.FromArgb(255, 253, 247);
            informationText.ForeColor = Theme.Ink;
            var actions = Row(stopInformation, supplementInformation, confirmInformation, viewTaskImage);
            actions.Dock = DockStyle.Top;
            actions.Name = "informationActions";
            stopInformation.Click += (s, e) => StopAccountAction();
            supplementInformation.Click += (s, e) => RunAccountAction(true, supplement: true);
            supplementInformation.AccessibleDescription = "重新读取当前图鉴或最近一次已保存扫描中的漏项";
            confirmInformation.Click += (s, e) => ConfirmLevels(mapTools.StarLevel, mapTools.HomeLevel, "可手动修正已读取的等级。");
            viewTaskImage.Click += (s, e) => ShowTaskImage();
            informationPane.Controls.Add(informationText);
            informationPane.Controls.Add(actions);
        }

        private void SizeInformationPane(int width, int height)
        {
            int minimum = RowHeight(informationPane.Controls["informationActions"], width) + Font.Height * 5 + 10;
            informationPane.Size = new Size(width, Math.Max(height, minimum));
        }

        private async void RunAccountAction(bool scanning, bool supplement = false)
        {
            if (closing || AccountActionRunning || !mapToolsReady || (scanning && scannerReading)) return;
            if (supplement && !CanSupplementCatalog) return;
            if (scanning && !RuntimeSetup.HasScanStorage())
            {
                MessageBox.Show(this, RuntimeSetup.ScanStorageUnavailable, "无法保存扫描记录", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
            if (!await EnsureRecognitionReady() || closing || AccountActionRunning || (scanning && scannerReading)) return;
            if (supplement && !CanSupplementCatalog) return;
            CatalogSupplement plan = supplement ? SelectCatalogSupplement() : null;
            if (plan != null && plan.Account == null &&
                MessageBox.Show(this, "这份档案已确认 " + plan.Previous.Count + " 种。请确认现在登录的是该轮扫描所用的账号。\r\n" +
                    "补扫只读取缺失条目，合并结果会标为「账号待核对」。",
                    "补扫最近图鉴", MessageBoxButtons.OKCancel, MessageBoxIcon.Information) != DialogResult.OK) return;
            SelectSection(Section.Information);
            if (scanning) ResetLiveRewardFrames();
            else InvalidateLiveRewards();
            var run = new CancellationTokenSource();
            accountRun = run;
            if (scanning)
            {
                catalogRunFailure = null;
                scanStatus = supplement ? "正在连接游戏并准备补扫漏项…" : "正在连接游戏并准备重新扫描图鉴…";
            }
            else informationStatus = "正在连接游戏并准备读取账号信息…";
            ResetFrames("正在读取游戏界面");
            UpdateAccountButtons();
            ShowInformation();
            try
            {
                bool minimized;
                if (game == null || !game.TryGetMinimized(out minimized)) Connect();
                GameWindow attached = game;
                if (attached == null) throw new InvalidOperationException(gameStatus.Text);
                var session = new AccountSession(attached, attached.ActivateForAccountAction(), run.Token, scanning);
                if (scanning) activeScanner = new CatalogScanRun(mapTools.NewScannerPath(), supplement);
                await Task.Delay(250, run.Token);
                RequireAccountSession(session);
                if (scanning) await RescanCatalog(session, activeScanner, plan);
                else await UpdateGameInformation(session);
            }
            catch (OperationCanceledException)
            {
                if (scanning) scanStatus = catalogRunFailure = "已结束图鉴扫描，继续显示上次有效进度。";
                else informationStatus = "已结束读取。已识别的结果已保存。";
            }
            catch (Exception error)
            {
                if (scanning) scanStatus = catalogRunFailure = "图鉴扫描或保存失败，继续显示上次有效进度。" + error.GetBaseException().Message;
                else informationStatus = "账号读取已中止。" + error.GetBaseException().Message;
            }
            finally
            {
                activeScanner = null;
                accountRun = null;
                run.Dispose();
                if (!closing)
                {
                    ResetFrames("等待小地图画面");
                    UpdateAccountButtons();
                    RefreshChipoList();
                }
            }
        }

        private async Task<bool> EnsureRecognitionReady()
        {
            Task<bool> pending = recognitionSetup ?? (recognitionSetup = CheckRecognition());
            try { return await pending; }
            finally { if (recognitionSetup == pending) recognitionSetup = null; }
        }

        private async Task<bool> CheckRecognition()
        {
            RecognitionState state = await Task.Run((Func<RecognitionState>)ScreenText.CheckChineseOcr);
            if (state == RecognitionState.Ready) return true;
            if (closing || IsDisposed) return false;
            if (state == RecognitionState.Unavailable)
            {
                MessageBox.Show(this, "Windows 识别服务无法启动。你可以继续使用地图。", "识别暂时不可用",
                    MessageBoxButtons.OK, MessageBoxIcon.Information);
                return false;
            }
            using (var dialog = new RecognitionSetupDialog(RuntimeSetup.InstallRecognition))
                return dialog.ShowDialog(this) == DialogResult.OK;
        }

        private void RequireAccountSession(AccountSession session)
        {
            session.Stop.ThrowIfCancellationRequested();
            if (closing || game != session.Game) throw new InvalidOperationException("游戏窗口已更换，请重新开始。");
            session.Game.RequireAccountWindow(session.Client);
        }

        private async Task<T> WaitAccountScreen<T>(AccountSession session, Func<Bitmap, T> recognize, string waiting,
            int timeout = PageWait, Func<T, bool> accept = null)
        {
            if (session.Scanning) scanStatus = waiting;
            else informationStatus = waiting;
            ShowInformation();
            long settling = session.ObserveAfter - AppClock.Now;
            if (settling > 0) await Task.Delay((int)settling, session.Stop);
            long deadline = AppClock.Now + timeout;
            while (AppClock.Now < deadline)
            {
                RequireAccountSession(session);
                int frameTimeout = (int)Math.Min(PageWait, Math.Max(1, deadline - AppClock.Now));
                CaptureQueue.Request request = captures.Start(session.Game.Identity, AppClock.Now + frameTimeout);
                if (request != null)
                {
                    Task<Tuple<T, Exception>> read = ReadAccountFrame(session, request, recognize);
                    using (var delay = CancellationTokenSource.CreateLinkedTokenSource(session.Stop))
                    {
                        if (await Task.WhenAny(read, Task.Delay(frameTimeout, delay.Token)) == read)
                        {
                            delay.Cancel();
                            RequireAccountSession(session);
                            Tuple<T, Exception> result = await read;
                            if (result.Item2 != null) throw result.Item2;
                            if ((object)result.Item1 != null && (accept == null || accept(result.Item1))) return result.Item1;
                        }
                        else captures.Reset();
                    }
                }
                await Task.Delay(session.Scanning ? 60 : 220, session.Stop);
            }
            return default(T);
        }

        private async Task<Tuple<T, Exception>> ReadAccountFrame<T>(AccountSession session, CaptureQueue.Request request,
            Func<Bitmap, T> recognize)
        {
            T value = default(T);
            Exception error = null;
            try
            {
                value = await Task.Run(() =>
                {
                    Bitmap capture;
                    try { capture = session.Game.CaptureClient(); }
                    catch (InvalidOperationException) { return default(T); }
                    using (capture)
                    {
                        if (session.Stop.IsCancellationRequested ||
                            GameWindow.IsLoadingScreen(capture, new Rectangle(Point.Empty, capture.Size)))
                            return default(T);
                        return recognize(capture);
                    }
                });
            }
            catch (Exception failure) { error = failure.GetBaseException(); }
            return captures.Finish(request, AppClock.Now) ? Tuple.Create(value, error) : Tuple.Create(default(T), (Exception)null);
        }

        private static T RequireRead<T>(T? value, string missing) where T : struct
        {
            if (!value.HasValue) throw new InvalidOperationException(missing);
            return value.Value;
        }

        private async Task<AccountPage> InitialAccountPage(AccountSession session)
        {
            return RequireRead(await WaitAccountScreen(session, ScreenText.ReadAccountPage, "正在确认游戏当前画面…"),
                "没有识别到可操作的游戏页面。请在普通游玩画面重新点击。");
        }

        private async Task<AccountPage> CloseAccountPages(AccountSession session, bool keepProfile)
        {
            AccountPage page = await InitialAccountPage(session);
            for (int i = 0; i < 5; i++)
            {
                if (page == AccountPage.Hud || (keepProfile && page == AccountPage.Profile)) return page;
                AccountPage previous = page;
                if (page == AccountPage.HomeEntry || page == AccountPage.HomeExit)
                {
                    RequireRead(await WaitAccountScreen(session, image => ScreenText.CanCancelHomePrompt(image) ?
                        (bool?)true : null, "正在确认家园提示框的取消按钮…"), "请关闭家园提示后再试。");
                    await session.Click(new Point(952, 662));
                }
                else await session.Click(page == AccountPage.CatalogFilter ? new Point(1680, 254) : CloseGamePage);
                page = RequireRead(await WaitAccountScreen(session, image =>
                {
                    AccountPage? next = ScreenText.ReadAccountPage(image);
                    return next == previous ? null : next;
                }, "正在返回游戏上一页…"), "未确认页面已关闭。");
            }
            throw new InvalidOperationException("未能返回游戏的操作画面。");
        }

        private async Task OpenAccountProfile(AccountSession session)
        {
            session.Key(Keys.Escape);
            RequireRead(await WaitAccountScreen(session, image => ScreenText.IsProfile(image) ? (bool?)true : null,
                "正在打开游戏菜单…"), "未能确认游戏菜单。");
        }

        private async Task<MainStoryProgress> ReadStory(AccountSession session)
        {
            bool? selected = await WaitAccountScreen(session, image =>
                ScreenText.IsTasks(image) ? (bool?)ScreenText.IsStoryTab(image) : null, "正在确认任务页…");
            if (!selected.HasValue) return null;
            if (!selected.Value) await session.Click(new Point(657, 984));
            MainStoryProgress previous = null;
            return await WaitAccountScreen(session, image =>
            {
                MainStoryProgress current = ScreenText.ReadMainStory(image);
                bool confirmed = previous != null && current != null &&
                    current.Title == previous.Title && current.Objective == previous.Objective;
                previous = current;
                return confirmed ? current : null;
            }, "正在读取「星之旅谣」当前主线…");
        }

        private void SaveInformation(int? stars, int? home, MainStoryProgress story)
        {
            if (!stars.HasValue && !home.HasValue && story == null) return;
            mapTools.UpdateAccount(stars, home, story);
            ShowLevels();
            ShowInformation();
        }

        private async Task UpdateGameInformation(AccountSession session)
        {
            AccountPage page = await InitialAccountPage(session);
            MainStoryProgress story = null;
            if (page == AccountPage.Tasks)
            {
                story = await ReadStory(session);
                SaveInformation(null, null, story);
            }
            await CloseAccountPages(session, false);
            AccountHud hud = await WaitAccountScreen(session, image => ScreenText.IsHud(image) ?
                new AccountHud(ScreenText.IsOwnHome(image), ScreenText.ReadHomeLevel(image), ScreenText.ReadTrackedTasks(image)) : null,
                "正在核对角色是否在家园…");
            if (hud == null) throw new InvalidOperationException("未能识别普通游玩画面。");
            int? home = hud.HomeLevel;
            SaveInformation(null, home, null);

            await OpenAccountProfile(session);
            int? stars = await WaitAccountScreen(session, ScreenText.ReadStarLevel, "正在读取星识等级…");
            SaveInformation(stars, null, null);

            if (story == null)
            {
                bool? taskEntry = await WaitAccountScreen(session, image => ScreenText.HasTaskButton(image) ? (bool?)true : null,
                    "正在寻找游戏菜单中的任务入口…");
                if (taskEntry.HasValue)
                {
                    await session.Click(new Point(1283, 57));
                    story = await ReadStory(session);
                    SaveInformation(null, null, story);
                }
                AccountPage returned = await CloseAccountPages(session, true);
                if (returned == AccountPage.Hud && !hud.AtHome) await OpenAccountProfile(session);
            }

            if (story != null && story.Objective == null)
            {
                string tracked = ScreenText.MatchTrackedObjective(story.Title, hud.TrackedTasks);
                if (tracked != null)
                {
                    story = new MainStoryProgress(story.Title, tracked, story.Image);
                    SaveInformation(null, null, story);
                }
            }

            if (hud.AtHome)
            {
                await CloseAccountPages(session, false);
                if (!home.HasValue)
                {
                    home = await WaitAccountScreen(session, ScreenText.ReadHomeLevel, "正在读取家园等级…");
                    SaveInformation(null, home, null);
                }
            }
            else
            {
                RequireRead(await WaitAccountScreen(session, image => ScreenText.HasHomeButton(image) ? (bool?)true : null,
                    "正在寻找家园入口…"), "未能确认家园入口。");
                await session.Click(new Point(775, 995));
                RequireRead(await WaitAccountScreen(session, image => ScreenText.IsHomeEntry(image) ? (bool?)true : null,
                    "正在核对进入家园提示…"), "未能确认进入家园提示。");
                await session.Click(new Point(1258, 662));
                RequireRead(await WaitAccountScreen(session, image => ScreenText.IsOwnHome(image) ? (bool?)true : null,
                    "正在等待自己的家园加载…", HomeLoadWait), "未能确认已进入自己的家园。");
                home = await WaitAccountScreen(session, ScreenText.ReadHomeLevel, "正在读取家园等级…");
                SaveInformation(null, home, null);
                RequireRead(await WaitAccountScreen(session, image => ScreenText.CanLeaveHome(image) ? (bool?)true : null,
                    "正在核对离开家园入口…"), "未能确认离开家园入口。");
                session.Key(Keys.H);
                AccountPage landing = RequireRead(await WaitAccountScreen(session, image =>
                    ScreenText.IsHomeExit(image) ? (AccountPage?)AccountPage.HomeExit :
                    ScreenText.IsWorldHud(image) ? (AccountPage?)AccountPage.Hud : null,
                    "正在核对离开家园提示…", HomeLoadWait), "没有识别到离开家园确认或游戏地图。");
                if (landing == AccountPage.HomeExit)
                {
                    await session.Click(new Point(1258, 662));
                    RequireRead(await WaitAccountScreen(session, image => ScreenText.IsWorldHud(image) ?
                        (bool?)true : null, "正在返回进入家园前的地图…", HomeLoadWait), "未能确认已返回游戏地图。");
                }
            }

            var missing = new List<string>();
            if (!stars.HasValue) missing.Add("星识等级");
            if (!home.HasValue) missing.Add("家园等级");
            if (story == null) missing.Add("主线进度");
            else if (story.Objective == null && story.Title != MainStoryProgress.NoTask) missing.Add("主线当前目标");
            informationStatus = missing.Count == 0 ? "账号信息已更新。" : "已保存识别结果。未读到" + string.Join("、", missing) + "。";
        }

        private async Task<AccountPage> OpenCatalogForScan(AccountSession session, AccountPage page)
        {
            if (page != AccountPage.CatalogList && page != AccountPage.CatalogDetail && page != AccountPage.CatalogFilter)
            {
                page = await CloseAccountPages(session, true);
                if (page == AccountPage.Hud) await OpenAccountProfile(session);
                RequireRead(await WaitAccountScreen(session, image => ScreenText.HasCatalogButton(image) ? (bool?)true : null,
                    "正在寻找「星临图志」入口…"), "未能确认星临图志入口。");
                await session.Click(new Point(1344, 995));
                page = RequireRead(await WaitAccountScreen(session, ScreenText.ReadCatalogPage, "正在打开星临图志…"),
                    "未能确认星临图志已打开。");
            }
            return await ResetCatalogFilters(session, page);
        }

        private async Task<string> ConfirmScanAccount(AccountSession session, ScanAccountEvidence evidence)
        {
            var read = await WaitAccountScreen(session, image => Tuple.Create(ScreenText.IsHud(image) ?
                ScreenText.ReadHudRewardAccount(image) : null), "正在核对游戏画面上的账号标记…", 3000,
                sample => evidence.Observe(sample.Item1) || evidence.Conflicting);
            return read == null || evidence.Conflicting ? null : read.Item1;
        }

        private async Task RescanCatalog(AccountSession session, CatalogScanRun scan, CatalogSupplement supplement)
        {
            string stopped = null;
            string accountBefore = null, accountAfter = null;
            var beforeEvidence = new ScanAccountEvidence();
            var afterEvidence = new ScanAccountEvidence();
            try
            {
                if (chipoCatalog == null)
                    chipoCatalog = await Task.Run(() => WikiClient.LoadChipoCatalog(session.Stop), session.Stop);
                AccountPage start = await InitialAccountPage(session);
                if (start != AccountPage.Hud)
                {
                    bool readPageAgain = false;
                    try { start = await CloseAccountPages(session, false); }
                    catch (InvalidOperationException)
                    {
                        RequireAccountSession(session);
                        readPageAgain = true;
                    }
                    if (readPageAgain) start = await InitialAccountPage(session);
                }
                if (start == AccountPage.Hud)
                {
                    accountBefore = await ConfirmScanAccount(session, beforeEvidence);
                }
                if (accountBefore != null) ActivateRewardAccount(session.Game, accountBefore, AppClock.Now);
                if (supplement != null && (beforeEvidence.Conflicting || (supplement.Account != null && accountBefore != supplement.Account)))
                {
                    if (accountBefore == null) InvalidateLiveRewards();
                    throw new InvalidOperationException("无法确认与上次扫描属于同一账号，原档案仍可使用。");
                }
                AccountPage page = await OpenCatalogForScan(session, start);
                if (supplement == null) await ScanCatalogRail(session, scan, page);
                else
                {
                    var indexes = Enumerable.Range(0, chipoCatalog.Length).ToDictionary(i => chipoCatalog[i].Number, StringComparer.Ordinal);
                    await EnterCatalogInformation(session, page, indexes);
                    await RetryUnconfirmedCatalogCards(session, scan, indexes, PendingCatalogIndexes(chipoCatalog, supplement.Previous));
                }
                RequireAccountSession(session);
                if ((scan.Records.Count != 0 || supplement != null) && (accountBefore != null || supplement != null))
                {
                    try { await CloseAccountPages(session, false); }
                    catch (InvalidOperationException) { RequireAccountSession(session); }
                    accountAfter = await ConfirmScanAccount(session, afterEvidence);
                    if (accountAfter != null) ActivateRewardAccount(session.Game, accountAfter, AppClock.Now);
                    else if (supplement != null) InvalidateLiveRewards();
                }
            }
            catch (OperationCanceledException) { stopped = "已结束图鉴扫描。"; }
            catch (Exception error) { stopped = error.GetBaseException().Message; }
            if (closing) return;

            if (scan.Records.Count == 0)
            {
                scanStatus = (supplement == null ? "本轮未确认图鉴条目，继续显示上次记录。" :
                    "本轮未能补确认漏项，继续显示上次记录。") + "\r\n" + (stopped ?? scan.RetryProblem);
                if (supplement != null) scanStatus += PendingCatalogStatus(supplement.Previous);
                else if (stopped == null && scan.FirstPassCount.HasValue) scanStatus += PendingCatalogStatus(scan.Records);
                catalogRunFailure = scanStatus;
                return;
            }

            string verifiedAccount = ScanAccountEvidence.Match(accountBefore, accountAfter);
            bool conflictingAccounts = beforeEvidence.Conflicting || afterEvidence.Conflicting ||
                (accountBefore != null && accountAfter != null && verifiedAccount == null);
            if (stopped == null && conflictingAccounts)
                stopped = "扫描前后核对到不同账号，本轮只保存为独立档案。";
            Dictionary<string, ScannedChipo> records = scan.Records;
            if (stopped == null && !session.Stop.IsCancellationRequested && supplement != null)
            {
                records = MergeSupplementRecords(supplement.Account, verifiedAccount, supplement.Previous, scan.Records,
                    confirmedStandalone: supplement.Account == null);
                if (records == null)
                {
                    stopped = "补扫结束时未能确认是原账号，原档案仍可使用。";
                    records = scan.Records;
                }
            }
            bool interrupted = stopped != null || session.Stop.IsCancellationRequested;
            bool resumableArchive = !conflictingAccounts && (supplement == null || !interrupted);
            try { SaveCatalogArchive(scan, records, resumableArchive); }
            catch (Exception error)
            {
                scanStatus = catalogRunFailure = "本轮图鉴档案保存失败，继续显示上次有效进度。" + error.GetBaseException().Message;
                return;
            }
            if (supplement != null && !supplement.VerifiedBase) verifiedAccount = null;
            if (resumableArchive) catalogArchiveRevision++;
            double elapsed = (AppClock.Now - scan.Started) / 1000.0;
            string coverage = supplement == null ?
                string.Format("本轮扫描 {0}/{1} 种 · 用时 {2:0.0} 秒", scan.Records.Count, chipoCatalog.Length, elapsed) :
                string.Format("本轮补扫确认 {0} 种 · 用时 {1:0.0} 秒", scan.Records.Count, elapsed);
            string recovered = scan.FirstPassCount.HasValue ?
                "补读确认 " + (scan.Records.Count - scan.FirstPassCount.Value) + " 种。" : "";
            if (interrupted)
            {
                if (resumableArchive && records.Count < chipoCatalog.Length)
                    recentCatalogSupplement = new CatalogSupplement(scan.Path, accountBefore, false, records);
                scanStatus = coverage + "，已单独保存。继续显示上次有效图鉴。" + recovered + "\r\n" + stopped;
                if (recentCatalogSupplement != null) scanStatus += "\r\n可用「补扫漏项」继续读取未确认条目。";
                catalogRunFailure = (stopped ?? "图鉴扫描已结束。") + "继续显示上次有效进度。";
                return;
            }
            try { mapTools.ApplyCatalogScan(scan.Path, verifiedAccount, chipoCatalog, scan.Records, session.Stop); }
            catch (OperationCanceledException)
            {
                scanStatus = catalogRunFailure = "已结束图鉴扫描。本轮已单独存档，继续显示上次有效进度。";
                return;
            }
            catch (Exception error)
            {
                scanStatus = catalogRunFailure = "本轮档案已保存，但应用图鉴进度失败，继续显示上次有效进度。" + error.GetBaseException().Message;
                return;
            }
            if (verifiedAccount == null && accountAfter == null) InvalidateLiveRewards();
            recentCatalogSupplement = records.Count < chipoCatalog.Length ?
                new CatalogSupplement(scan.Path, verifiedAccount ?? accountBefore, verifiedAccount != null, records) : null;
            ClearCorrectedRewardFailure(verifiedAccount, scan.Records);
            scannerPath = scannerLoadedPath = scan.Path;
            scannerProgress = records;
            scannerProblem = null;
            standaloneScanRewardAccount = IsStandaloneCatalogRun ? rewardAccount : null;
            standaloneRewardOwnership.Clear();
            catalogRunFailure = null;
            scanStatus = supplement == null ? coverage + (verifiedAccount == null ? "，账号未核实，本轮读数独立显示。" :
                "，已按本轮确认的物种更新账号图鉴。") + recovered :
                string.Format("本轮补扫确认 {0} 种 · 图鉴共 {1}/{2} 种 · 用时 {3:0.0} 秒，已更新对应物种。",
                    scan.Records.Count, records.Count, chipoCatalog.Length, elapsed);
            if (supplement != null && verifiedAccount == null) scanStatus += "\r\n账号待核对，合并结果独立显示。";
            if (scan.TailUnconfirmed) scanStatus += "\r\n末卡编号未确认，已采用本轮确认的条目。";
            if (scan.RetryProblem != null) scanStatus += "\r\n" + scan.RetryProblem;
            scanStatus += PendingCatalogStatus(records);
        }

        private string PendingCatalogStatus(IDictionary<string, ScannedChipo> records)
        {
            string[] pending = chipoCatalog.Where(species => !records.ContainsKey(species.Id)).Select(species => species.Label).ToArray();
            return pending.Length == 0 ? "" : "\r\n仍有 " + pending.Length + " 种待确认。\r\n" + string.Join("、", pending);
        }

        private void SaveCatalogArchive(CatalogScanRun scan, IDictionary<string, ScannedChipo> records, bool resumable)
        {
            if (scan.Archived || scan.Records.Count == 0) return;
            string path = resumable ? scan.Path : Path.Combine(Path.GetDirectoryName(scan.Path), "独立记录-" + Path.GetFileName(scan.Path));
            ScannerProgress.WriteNew(path, chipoCatalog, records);
            scan.Archived = true;
        }

        private async Task ScanCatalogRail(AccountSession session, CatalogScanRun scan, AccountPage start)
        {
            const int wheelBatch = 30;
            var indexes = Enumerable.Range(0, chipoCatalog.Length).ToDictionary(i => chipoCatalog[i].Number, StringComparer.Ordinal);
            await EnterCatalogInformation(session, start, indexes);
            CatalogRailCard[] cards = await WaitCatalogRail(session, indexes, "正在识别图鉴详情页下方的卡带…");
            while (cards[0].Index > 0)
            {
                int first = cards[0].Index;
                cards = await ScrollAndReadCatalogRail(session, indexes, -Math.Min(240, Math.Max(wheelBatch, first * 4 + 8)),
                    "正在从卡带返回图鉴开头…", next => next[0].Index < first);
            }

            var attempted = new HashSet<string>(StringComparer.Ordinal);
            int furthest = -1, stalled = 0;
            while (true)
            {
                RequireAccountSession(session);
                await ReadVisibleCatalogCards(session, scan, cards, indexes, attempted);
                int end = cards[cards.Length - 1].Index;
                if (end == chipoCatalog.Length - 1)
                {
                    scan.TailUnconfirmed = !cards[cards.Length - 1].NumberSignature.HasValue &&
                        !scan.Records.ContainsKey(chipoCatalog[end].Id);
                    break;
                }
                stalled = end > furthest ? 0 : stalled + 1;
                furthest = Math.Max(furthest, end);
                if (stalled >= 3)
                {
                    if (!CanRetryCatalogTail(chipoCatalog, end, scan.Records))
                        throw new InvalidOperationException("卡带连续滚动后没有出现新编号，未确认扫描到末尾。");
                    scan.TailUnconfirmed = true;
                    break;
                }
                cards = await ScrollAndReadCatalogRail(session, indexes, wheelBatch,
                    "正在批量滚动图鉴，已确认 " + scan.Records.Count + " 种…");
                for (int retries = 0; cards[0].Index > furthest + 1 && retries < 4; retries++)
                {
                    int gap = cards[0].Index - furthest;
                    cards = await ScrollAndReadCatalogRail(session, indexes, -Math.Min(wheelBatch, Math.Max(8, gap * 4)),
                        "正在回找滚动跳过的编号…");
                }
                if (cards[0].Index > furthest + 1)
                    throw new InvalidOperationException("卡带滚过了未检查的编号，未能重新对齐。");
            }
            if (scan.Records.Count < chipoCatalog.Length)
            {
                scan.FirstPassCount = scan.Records.Count;
                await RetryUnconfirmedCatalogCards(session, scan, indexes, PendingCatalogIndexes(chipoCatalog, scan.Records));
            }
            if (scan.TailUnconfirmed && scan.Records.ContainsKey(chipoCatalog[chipoCatalog.Length - 1].Id))
                scan.TailUnconfirmed = false;
            RequireRead(await WaitAccountScreen(session, image => ScreenText.IsCatalogInformation(image) ? (bool?)true : null,
                "正在核对图鉴扫描结果…", 1000), "图鉴信息页已关闭，扫描已停止。");
        }

        internal static bool CanRetryCatalogTail(ChipoSpecies[] catalog, int lastVisible,
            IDictionary<string, ScannedChipo> confirmed)
        {
            return catalog.Length >= 2 && lastVisible == catalog.Length - 2 &&
                confirmed.ContainsKey(catalog[lastVisible].Id);
        }

        private async Task RetryUnconfirmedCatalogCards(AccountSession session, CatalogScanRun scan,
            IDictionary<string, int> indexes, int[] pending)
        {
            var attempted = new HashSet<string>(StringComparer.Ordinal);
            CatalogRailCard[] cards = null;
            foreach (int index in pending)
            {
                string status = "正在回找待确认条目 " + chipoCatalog[index].Label + "…";
                int lastScroll = 0, stationary = 0, readAttempts = 0;
                for (int step = 0; ; step++)
                {
                    RequireAccountSession(session);
                    if (cards == null)
                        cards = await WaitCatalogRail(session, indexes, status, allowUnconfirmed: true);
                    if (cards == null)
                    {
                        scan.RetryProblem = "补读时未能重新确认卡带位置。";
                        return;
                    }
                    CatalogRailCard target = cards.FirstOrDefault(card => card.Index == index && CanReadCatalogCard(card, true));
                    if (target != null)
                    {
                        CatalogRailCard[] relocated = await ReadVisibleCatalogCards(session, scan, new[] { target }, indexes, attempted, true);
                        bool clicked = attempted.Remove(target.Species.Id);
                        if (scan.Records.ContainsKey(target.Species.Id))
                        {
                            if (clicked) cards = null;
                            break;
                        }
                        if (clicked)
                        {
                            cards = null;
                            if (++readAttempts >= 2 || step >= 8) break;
                            continue;
                        }
                        if (relocated == null)
                        {
                            scan.RetryProblem = "补读时未能重新确认卡带位置。";
                            return;
                        }
                        cards = relocated;
                        if (cards.Any(card => card.Index == index && card.Undiscovered == true && card.NumberSignature.HasValue))
                            continue;
                    }
                    if (step >= 8 || stationary >= 2) break;

                    CatalogRailCard left = cards[0], right = cards[cards.Length - 1];
                    lastScroll = stationary == 1 ? -Math.Sign(lastScroll) * 4 :
                        CatalogRetryScrollNotches(left.Index, right.Index, index, lastScroll);
                    cards = await ScrollAndReadCatalogRail(session, indexes, lastScroll, status, allowUnconfirmed: true);
                    if (cards == null)
                    {
                        scan.RetryProblem = "补读时未能重新确认卡带位置。";
                        return;
                    }
                    CatalogRailCard nextLeft = cards[0], nextRight = cards[cards.Length - 1];
                    stationary = nextLeft.Index == left.Index && nextLeft.Left == left.Left &&
                        nextRight.Index == right.Index && nextRight.Left == right.Left ? stationary + 1 : 0;
                }
            }
        }

        internal static int[] PendingCatalogIndexes(ChipoSpecies[] catalog, IDictionary<string, ScannedChipo> recorded)
        {
            return Enumerable.Range(0, catalog.Length).Reverse().Where(index => !recorded.ContainsKey(catalog[index].Id)).ToArray();
        }

        internal static Dictionary<string, ScannedChipo> MergeSupplementRecords(string expected, string confirmed,
            IDictionary<string, ScannedChipo> previous, IDictionary<string, ScannedChipo> added, bool confirmedStandalone = false)
        {
            if (expected == null ? !confirmedStandalone : !MapToolState.IsRewardAccount(expected) || confirmed != expected) return null;
            var result = new Dictionary<string, ScannedChipo>(previous, StringComparer.Ordinal);
            foreach (var row in added) result.Add(row.Key, row.Value);
            return result;
        }

        internal static int CatalogRetryScrollNotches(int first, int last, int target, int previousScroll)
        {
            // 实机的 30 格滚轮约对应七张卡。根据每次识别到的位置修正，并在跨过目标时缩短步长。
            int offset = target - (first + last) / 2;
            if (offset == 0) return previousScroll < 0 ? 4 : -4;
            int direction = Math.Sign(offset);
            int notches = Math.Min(240, Math.Max(4, Math.Abs(offset) * 4));
            if (previousScroll != 0 && Math.Sign(previousScroll) != direction)
                notches = Math.Min(notches, Math.Max(2, Math.Abs(previousScroll) / 2));
            return direction * notches;
        }

        private async Task EnterCatalogInformation(AccountSession session, AccountPage page, IDictionary<string, int> indexes)
        {
            if (page == AccountPage.CatalogList)
            {
                CatalogListFrame list = await WaitAccountScreen(session, image => ScreenText.ReadCatalogList(image, chipoCatalog, indexes),
                    "正在寻找可以展开详情的奇波…");
                CatalogCardFrame card = list == null ? null : list.Cards.FirstOrDefault(item => item.Undiscovered == false);
                if (card == null) throw new InvalidOperationException("当前图鉴列表没有识别到可展开详情的已发现奇波。");
                await session.Click(card.ClickPoint);
            }
            bool information = RequireRead(await WaitAccountScreen(session, image =>
                ScreenText.ReadCatalogPage(image) == AccountPage.CatalogDetail ? (bool?)ScreenText.IsCatalogInformation(image) : null,
                "正在确认游戏图鉴的信息页…"), "没有识别到奇波详情页。");
            if (!information) await session.Click(new Point(825, 53));
        }

        private async Task<CatalogRailCard[]> WaitCatalogRail(AccountSession session, IDictionary<string, int> indexes,
            string status, Func<CatalogRailCard[], bool> accept = null, bool allowUnconfirmed = false)
        {
            CatalogRailCard[] cards = await WaitAccountScreen(session, image =>
            {
                CatalogRailCard[] frame = ScreenText.ReadCatalogRail(image, chipoCatalog, indexes);
                return frame != null && frame.Length >= 2 && (accept == null || accept(frame)) ? frame : null;
            }, status);
            if (cards == null && !allowUnconfirmed) throw new InvalidOperationException("未确认详情页卡带的编号或滚动位置。");
            return cards;
        }

        private async Task<CatalogRailCard[]> ScrollAndReadCatalogRail(AccountSession session, IDictionary<string, int> indexes,
            int notches, string status, Func<CatalogRailCard[], bool> accept = null, bool allowUnconfirmed = false)
        {
            RequireRead(await WaitAccountScreen(session, image => ScreenText.IsCatalogInformation(image) ? (bool?)true : null,
                status, 1600), "图鉴信息页已关闭，扫描已停止。");
            await session.ScrollCatalog(notches);
            return await WaitCatalogRail(session, indexes, status, accept, allowUnconfirmed);
        }

        private static bool CanReadCatalogCard(CatalogRailCard card, bool retrying)
        {
            return retrying ? card.NumberSignature.HasValue && (card.Undiscovered.HasValue || card.Species.RewardGoal > 0) :
                card.Undiscovered.HasValue;
        }

        private async Task<CatalogRailCard[]> ReadVisibleCatalogCards(AccountSession session, CatalogScanRun scan, CatalogRailCard[] cards,
            IDictionary<string, int> indexes, HashSet<string> attempted, bool retrying = false)
        {
            CatalogRailCard[] relocated = null;
            CatalogRailCard nextVerified = null;
            long nextVerifiedAt = 0;
            for (int index = 0; index < cards.Length; index++)
            {
                CatalogRailCard card = cards[index];
                RequireAccountSession(session);
                if (scan.Records.ContainsKey(card.Species.Id) || !CanReadCatalogCard(card, retrying)) continue;
                if (card.Undiscovered == true || card.Species.RewardGoal == 0)
                {
                    scan.Records[card.Species.Id] = ScannerProgress.Create(card.Species,
                        card.Undiscovered == true ? "undiscovered" : "no_reward", null);
                    continue;
                }
                if (attempted.Contains(card.Species.Id)) continue;
                string status = string.Format("已确认 {0}/{1} 种 · 正在{2} {3}。按住 F8 可停止。",
                    scan.Records.Count, chipoCatalog.Length, retrying ? "补读" : "读取", card.Species.Label);
                CatalogRailCard target = card;
                bool? present = nextVerified == card && AppClock.Now - nextVerifiedAt <= 220 ? (bool?)true : await WaitAccountScreen(session,
                    image => ScreenText.IsCatalogRailCard(image, target) ? (bool?)true : null, status, 650);
                nextVerified = null;
                if (!present.HasValue)
                {
                    relocated = await WaitCatalogRail(session, indexes, "正在核对卡片位置…", allowUnconfirmed: retrying);
                    if (relocated == null) return null;
                    target = relocated.FirstOrDefault(candidate => candidate.Species == card.Species &&
                        candidate.Undiscovered != true && CanReadCatalogCard(candidate, retrying));
                    if (target == null) continue;
                }
                attempted.Add(card.Species.Id);
                await session.Click(target.ClickPoint, retrying ? 230 : 80, retrying ? 65 : 40);
                ScannedChipo first = await WaitAccountScreen(session, image => ScreenText.ReadCatalogReward(image, card.Species, retrying), status, 2000);
                if (first == null) continue;
                CatalogRailCard next = retrying ? null : cards.Skip(index + 1).FirstOrDefault(candidate =>
                    candidate.Undiscovered == false && candidate.Species.RewardGoal > 0 &&
                    !attempted.Contains(candidate.Species.Id) && !scan.Records.ContainsKey(candidate.Species.Id));
                bool nextPresent = false;
                long nextObserved = 0;
                await Task.Delay(35, session.Stop);
                ScannedChipo confirmed = await WaitAccountScreen(session, image =>
                {
                    long observed = AppClock.Now;
                    ScannedChipo current = ScreenText.ReadCatalogReward(image, card.Species, retrying, confirming: first != null);
                    bool matches = current != null && first != null && current.Status == first.Status && current.Remaining == first.Remaining;
                    first = first == null ? current : null;
                    nextPresent = matches && next != null && ScreenText.IsCatalogRailCard(image, next, signatureOnly: true);
                    if (nextPresent) nextObserved = observed;
                    return matches ? current : null;
                }, status, 1200);
                if (confirmed != null)
                {
                    scan.Records[card.Species.Id] = confirmed;
                    if (nextPresent)
                    {
                        nextVerified = next;
                        nextVerifiedAt = nextObserved;
                    }
                }
            }
            return relocated;
        }

        private async Task<AccountPage> ResetCatalogFilters(AccountSession session, AccountPage page)
        {
            if (page != AccountPage.CatalogFilter)
                await session.Click(page == AccountPage.CatalogList ? new Point(155, 993) : new Point(256, 958));
            RequireRead(await WaitAccountScreen(session, image => ScreenText.IsCatalogFilterPanel(image) ? (bool?)true : null,
                "正在核对图鉴筛选…"),
                "未能确认图鉴的筛选设置。");
            await session.Click(new Point(1152, 874));
            RequireRead(await WaitAccountScreen(session, image => ScreenText.ReadCatalogFilter(image) == false ?
                (bool?)true : null, "正在清除图鉴筛选…"), "未能确认图鉴筛选已清除。");
            await session.Click(new Point(1450, 874));
            return RequireRead(await WaitAccountScreen(session, ScreenText.ReadCatalogPage, "正在确认未筛选的图鉴…"),
                "未能确认图鉴已返回卡片页面。");
        }

        private void StopAccountAction()
        {
            if (accountRun != null) accountRun.Cancel();
            if (closing && activeScanner != null)
            {
                try { SaveCatalogArchive(activeScanner, activeScanner.Records, !activeScanner.IsSupplement); }
                catch (Exception error) { Trace.TraceWarning("无法保存本轮图鉴扫描。{0}", error.Message); }
            }
        }

        private void UpdateAccountButtons()
        {
            readInformation.Enabled = mapToolsReady && !AccountActionRunning;
            rescanCatalog.Enabled = chipoRescan.Enabled = mapToolsReady && !AccountActionRunning && !scannerReading;
            supplementInformation.Enabled = chipoSupplement.Enabled = CanSupplementCatalog;
        }

        private void ShowInformation()
        {
            if (closing || section != Section.Information) return;
            stopInformation.Enabled = AccountActionRunning;
            confirmInformation.Enabled = mapToolsReady && !AccountActionRunning;
            var story = mapTools.MainStory;
            viewTaskImage.Enabled = story != null && story.Image != null && !AccountActionRunning;
            string storyText = story == null ? "待自动读取" : story.Title;
            if (story != null && story.Objective != null) storyText += Environment.NewLine + "当前目标  " + story.Objective;
            string report = string.Join(Environment.NewLine, new[]
            {
                "星识 " + LevelText(mapTools.StarLevel) + "　家园 " + LevelText(mapTools.HomeLevel),
                "主线进度  " + storyText, informationStatus ?? "", scanStatus ?? ""
            }).TrimEnd();
            if (informationText.Text != report) informationText.Text = report;
        }

        private void ShowTaskImage()
        {
            MainStoryProgress story = mapTools.MainStory;
            if (story == null || story.Image == null) return;
            using (var dialog = SmallDialog("主线任务原图", 610, 210))
            using (var stream = new MemoryStream(story.Image, writable: false))
            using (var image = Image.FromStream(stream))
            {
                dialog.Controls.Add(new PictureBox { Dock = DockStyle.Fill, Image = image,
                    SizeMode = PictureBoxSizeMode.Zoom, AccessibleName = "游戏任务页中的主线标题和目标" });
                dialog.ShowDialog(this);
            }
        }
    }
}

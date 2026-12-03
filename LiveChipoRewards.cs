using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace StarbondMap
{
    internal sealed class ChipoRewardNotice
    {
        internal readonly ChipoSpecies Species;
        internal readonly int Remaining;

        internal ChipoRewardNotice(ChipoSpecies species, int remaining) { Species = species; Remaining = remaining; }

        internal bool SameAs(ChipoRewardNotice other)
        {
            return other != null && other.Species.Id == Species.Id && other.Remaining == Remaining;
        }
    }

    internal sealed class ChipoRewardFrame
    {
        internal readonly bool AccountScreen, ProgressText;
        internal readonly ChipoRewardNotice Notice;
        internal readonly string AccountMarker;
        internal ChipoRewardFrame(bool accountScreen, bool progressText, ChipoRewardNotice notice,
            string accountMarker = null)
        {
            AccountScreen = accountScreen; ProgressText = progressText; Notice = notice;
            AccountMarker = accountMarker;
        }
    }

    internal sealed class ChipoRewardNoticeGate
    {
        private ChipoRewardNotice previous, lastConfirmed;
        private int clearSamples;
        private bool ready;

        internal void Reset()
        {
            previous = null;
            lastConfirmed = null;
            clearSamples = 0;
            ready = false;
        }

        internal bool Observe(ChipoRewardNotice notice, bool hasProgress = false)
        {
            if (notice == null)
            {
                clearSamples = hasProgress ? 0 : Math.Min(2, clearSamples + 1);
                if (clearSamples == 2)
                {
                    ready = true;
                    lastConfirmed = null;
                }
                previous = null;
                return false;
            }
            clearSamples = 0;
            bool confirmed = ready && notice.SameAs(previous) && (lastConfirmed == null ||
                notice.Species.Id != lastConfirmed.Species.Id || notice.Remaining < lastConfirmed.Remaining);
            previous = notice;
            if (confirmed) lastConfirmed = notice;
            return confirmed;
        }
    }

    internal static partial class ScreenText
    {
        private static readonly Regex FieldReward = new Regex(
            @"^(?<name>.*?)奇波星结进度[:：]?(?<used>[1-9][0-9]?)/(?<total>[1-9][0-9]?)(?<reward>\+.*)?$",
            RegexOptions.CultureInvariant);
        private static readonly Regex FieldBonus = new Regex(@"^\+(?:奖励|(?:星识经验)?[1-9][0-9]{0,5}(?:星识经验)?)$",
            RegexOptions.CultureInvariant);
        private static readonly Regex FieldNameplate = new Regex(@"^Lv[.:]?[0-9]{1,3}(?<name>\p{IsCJKUnifiedIdeographs}.*)$",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
        private static readonly Regex FieldAccountMarker = new Regex(@"^U[I1|]D:?([0-9]{10,12})$",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
        private static readonly Rectangle FieldNameplateText = new Rectangle(191, 550, 220, 55);
        private static readonly Rectangle FieldNameplateRetry = Rectangle.FromLTRB(
            FieldNameplateText.Left - 12, FieldNameplateText.Top - 5, FieldNameplateText.Right, FieldNameplateText.Bottom);
        private static readonly Rectangle[] FieldRewardAreas =
        {
            new Rectangle(64, 618, 184, 52), new Rectangle(320, 617, 110, 52), new Rectangle(125, 1046, 200, 34)
        };

        internal sealed class RewardTextLine
        {
            internal readonly string Text;
            internal readonly RectangleF Bounds;
            internal RewardTextLine(string text, RectangleF bounds) { Text = text; Bounds = bounds; }
        }

        internal static ChipoRewardFrame ReadFieldReward(Bitmap game, ChipoSpecies[] catalog)
        {
            return Recognize(game, lines =>
            {
                RewardTextLine[] text = FieldRewardLines(lines).ToArray();
                bool account = text.Any(line =>
                {
                    string caption = Compact(line.Text);
                    return caption == "选择服务器" || caption == "点击进入游戏";
                });
                return new ChipoRewardFrame(account, text.Any(line => Compact(line.Text).Contains("星结进度")),
                    account ? null : ParseFieldReward(text, catalog));
            }, fastBitmap: true);
        }

        private static Rectangle ScaleFieldArea(Bitmap game, Rectangle area)
        {
            return Rectangle.FromLTRB(game.Width * area.Left / 1920, game.Height * area.Top / 1080,
                (int)Math.Ceiling(game.Width * area.Right / 1920.0), (int)Math.Ceiling(game.Height * area.Bottom / 1080.0));
        }

        internal static ChipoRewardFrame ReadFieldRewardLayout(Bitmap game, ChipoSpecies[] catalog)
        {
            Rectangle[] areas = FieldRewardAreas.Select(area => ScaleFieldArea(game, area)).ToArray();
            int scale = game.Width < 1450 ? 4 : 3;
            string[][] lines = ReadRegions(game, areas, scale);
            string account = ReadFieldAccountMarker(lines[2]);
            string progress = Compact(string.Concat(lines[0]));
            bool hasProgress = progress.Contains("星结进度");
            if (!hasProgress) return new ChipoRewardFrame(false, false, null, account);
            Match count = ReadFieldRewardCount(progress);
            string bonus = Compact(string.Concat(lines[1])).TrimEnd('.', '。');
            if (count == null || !FieldBonus.IsMatch(bonus))
            {
                string[][] retry = ReadRegions(game, areas, scale == 3 ? 4 : 3);
                if (count == null)
                {
                    progress = Compact(string.Concat(retry[0]));
                    count = ReadFieldRewardCount(progress);
                }
                if (!FieldBonus.IsMatch(bonus)) bonus = Compact(string.Concat(retry[1])).TrimEnd('.', '。');
                if (count == null || !FieldBonus.IsMatch(bonus)) return new ChipoRewardFrame(false, true, null, account);
            }
            Rectangle nameplate = ScaleFieldArea(game, FieldNameplateText);
            int nameScale = game.Width < 1450 ? 3 : 2;
            ChipoRewardNotice notice = ParseFieldRewardLayout(
                ReadRegion(game, nameplate, nameScale, FieldNameplateInk),
                progress, bonus, catalog);
            if (notice == null)
                notice = ParseFieldRewardLayout(ReadRegion(game, nameplate, nameScale), progress, bonus, catalog);
            if (notice == null)
                notice = ParseFieldRewardLayout(ReadRegion(game, nameplate, 4, FieldNameplateInk), progress, bonus, catalog);
            if (notice == null && nameScale != 3)
                notice = ParseFieldRewardLayout(ReadRegion(game, nameplate, 3, FieldNameplateInk), progress, bonus, catalog);
            if (notice == null && nameScale == 3)
            {
                int horizontalInset = (int)Math.Round(game.Width * 12 / 1920.0);
                int verticalInset = (int)Math.Round(game.Height * 5 / 1080.0);
                var tighter = Rectangle.FromLTRB(nameplate.Left, nameplate.Top + verticalInset,
                    nameplate.Right - horizontalInset, nameplate.Bottom - verticalInset);
                notice = ParseFieldRewardLayout(ReadRegion(game, tighter, 2), progress, bonus, catalog);
            }
            if (notice == null)
                notice = ParseFieldRewardLayout(ReadRegion(game, ScaleFieldArea(game, FieldNameplateRetry), 3), progress, bonus, catalog);
            return new ChipoRewardFrame(false, true, notice, account);
        }

        internal static string ReadHudRewardAccount(Bitmap game)
        {
            Rectangle area = ScaleFieldArea(game, FieldRewardAreas[2]);
            int scale = game.Width < 1450 ? 4 : 3;
            return ReadFieldAccountMarker(ReadRegion(game, area, scale));
        }

        private static bool FieldNameplateInk(int red, int green, int blue)
        {
            return Math.Max(red, Math.Max(green, blue)) < 120;
        }

        internal static ChipoRewardNotice ParseFieldRewardLayout(IEnumerable<string> nameplate, string progress, string bonus,
            ChipoSpecies[] catalog)
        {
            Match count = ReadFieldRewardCount(Compact(progress));
            if (count == null || !FieldBonus.IsMatch(Compact(bonus).TrimEnd('.', '。'))) return null;
            Match name = FieldNameplate.Match(Compact(string.Concat(nameplate)));
            return name.Success ? ConfirmFieldReward(catalog, name.Groups["name"].Value, count) : null;
        }

        private static Match ReadFieldRewardCount(string progress)
        {
            Match count = FieldReward.Match(progress);
            return count.Success && count.Groups["name"].Value.Length == 0 && count.Groups["reward"].Value.Length == 0 ? count : null;
        }

        private static string ReadFieldAccountMarker(IEnumerable<string> lines)
        {
            Match account = FieldAccountMarker.Match(Compact(string.Concat(lines)).TrimStart('[', '《', '引'));
            if (!account.Success) return null;
            using (SHA256 hash = SHA256.Create())
                return BitConverter.ToString(hash.ComputeHash(Encoding.ASCII.GetBytes(account.Groups[1].Value))).Replace("-", "");
        }

        private static ChipoRewardNotice ConfirmFieldReward(ChipoSpecies[] catalog, string name, Match progress)
        {
            ChipoSpecies[] species = catalog.Where(entry => Compact(entry.Name) == name).Take(2).ToArray();
            int used = int.Parse(progress.Groups["used"].Value, CultureInfo.InvariantCulture);
            int total = int.Parse(progress.Groups["total"].Value, CultureInfo.InvariantCulture);
            return species.Length == 1 && used <= total && species[0].RewardGoal == total ?
                new ChipoRewardNotice(species[0], total - used) : null;
        }

        private static IEnumerable<RewardTextLine> FieldRewardLines(IEnumerable lines)
        {
            Type lineType = WinRt("Windows.Media.Ocr.OcrLine", "Windows.Media");
            Type wordType = WinRt("Windows.Media.Ocr.OcrWord", "Windows.Media");
            PropertyInfo lineText = lineType.GetProperty("Text"), words = lineType.GetProperty("Words");
            PropertyInfo bounds = wordType.GetProperty("BoundingRect");
            PropertyInfo x = bounds.PropertyType.GetProperty("X"), y = bounds.PropertyType.GetProperty("Y"),
                width = bounds.PropertyType.GetProperty("Width"), height = bounds.PropertyType.GetProperty("Height");
            if (x == null || y == null || width == null || height == null) yield break;
            foreach (object line in lines)
            {
                RectangleF lineBounds = RectangleF.Empty;
                foreach (object word in (IEnumerable)words.GetValue(line, null))
                {
                    object rect = bounds.GetValue(word, null);
                    var box = new RectangleF(Convert.ToSingle(x.GetValue(rect, null)), Convert.ToSingle(y.GetValue(rect, null)),
                        Convert.ToSingle(width.GetValue(rect, null)), Convert.ToSingle(height.GetValue(rect, null)));
                    lineBounds = lineBounds.IsEmpty ? box : RectangleF.Union(lineBounds, box);
                }
                if (!lineBounds.IsEmpty) yield return new RewardTextLine((string)lineText.GetValue(line, null), lineBounds);
            }
        }

        internal static ChipoRewardNotice ParseFieldReward(IEnumerable<RewardTextLine> lines, ChipoSpecies[] catalog)
        {
            var text = lines.Select(line => new RewardTextLine(Compact(line.Text), line.Bounds)).ToArray();
            ChipoRewardNotice result = null;
            foreach (RewardTextLine line in text)
            {
                if (line.Text.Contains("星结失败") || line.Text.Contains("奖励次数已满")) return null;
                Match match = FieldReward.Match(line.Text);
                if (match.Success)
                {
                    string bonus = match.Groups["reward"].Value;
                    if (!FieldBonus.IsMatch(bonus))
                    {
                        if (bonus.Length != 0 || text.Count(other => FieldBonus.IsMatch(other.Text) &&
                            IsAdjacentFieldBonus(line.Bounds, other.Bounds)) != 1) return null;
                    }
                    string name = match.Groups["name"].Value;
                    if (name.Length == 0)
                    {
                        RewardTextLine[] candidates = text.Where(label => label.Bounds.Top < line.Bounds.Top &&
                            label.Bounds.Bottom <= line.Bounds.Top + 2 &&
                            line.Bounds.Top - label.Bounds.Bottom <= line.Bounds.Height * 2 &&
                            label.Bounds.Right > line.Bounds.Left && label.Bounds.Left < line.Bounds.Right &&
                            catalog.Any(entry => Compact(entry.Name) == label.Text)).Take(2).ToArray();
                        if (candidates.Length != 1) return null;
                        name = candidates[0].Text;
                    }
                    if (result != null) return null;
                    result = ConfirmFieldReward(catalog, name, match);
                    if (result == null) return null;
                }
            }
            return result;
        }

        private static bool IsAdjacentFieldBonus(RectangleF progress, RectangleF bonus)
        {
            bool beside = bonus.Left >= progress.Right - 2 && bonus.Left - progress.Right <= progress.Height * 2 &&
                bonus.Bottom > progress.Top && bonus.Top < progress.Bottom;
            bool below = bonus.Top >= progress.Bottom - 2 && bonus.Top - progress.Bottom <= progress.Height * 2 &&
                bonus.Left < progress.Right && bonus.Right > progress.Left;
            return beside || below;
        }
    }

    internal sealed partial class MainWindow
    {
        private readonly Timer liveRewardTimer = new Timer { Interval = 250 };
        private GameWindow rewardGame;
        private Guid rewardSession;
        private int rewardEpoch;
        private const int RewardAccountEvidenceWindow = 2000, ManualAccountEvidenceWindow = 10000;
        private int candidateRewardAccountSamples;
        private long? lastRewardAccountEvidence;
        private long nextRewardAttempt, nextAccountScreenCheck;
        private bool rewardReadBusy, liveRewardSaveFailed, rewardAccountEvidenceStale;
        private readonly ChipoRewardNoticeGate rewardNoticeGate = new ChipoRewardNoticeGate();
        private readonly Dictionary<string, bool> standaloneRewardOwnership = new Dictionary<string, bool>(StringComparer.Ordinal);
        private string standaloneScanRewardAccount;
        private string liveRewardStatus, liveRewardReadState, liveRewardFailure, lastRewardEvidence, rewardAccount, candidateRewardAccount;
        private string failedRewardSpecies, failedRewardAccount;

        private void InvalidateLiveRewards()
        {
            rewardGame = null;
            rewardSession = Guid.Empty;
            rewardAccount = candidateRewardAccount = null;
            candidateRewardAccountSamples = 0;
            lastRewardAccountEvidence = null;
            rewardAccountEvidenceStale = false;
            mapTools.EndLiveRewardSession();
            ResetLiveRewardFrames();
            standaloneRewardOwnership.Clear();
            liveRewardStatus = null;
            liveRewardFailure = null;
            liveRewardSaveFailed = false;
            failedRewardSpecies = failedRewardAccount = null;
            lastRewardEvidence = null;
        }

        private void ActivateRewardAccount(GameWindow attached, string account, long observedAt)
        {
            if (IsStandaloneCatalogRun && standaloneScanRewardAccount != null && account != standaloneScanRewardAccount)
                ShowCurrentScannerProgress();
            if (IsStandaloneCatalogRun && standaloneScanRewardAccount == null) standaloneScanRewardAccount = account;
            bool alreadyActive = rewardGame == attached && rewardAccount == account && rewardSession != Guid.Empty;
            if (!alreadyActive)
            {
                if (rewardGame == attached && rewardAccount == null && mapTools.TryVerifyLiveRewardSession(rewardSession, account))
                {
                    candidateRewardAccount = null;
                    candidateRewardAccountSamples = 0;
                    ResetLiveRewardFrames();
                }
                else
                {
                    InvalidateLiveRewards();
                    rewardGame = attached;
                    rewardSession = mapTools.BeginLiveRewardSession(account);
                }
                rewardAccount = account;
            }
            lastRewardAccountEvidence = observedAt;
            if (alreadyActive && !rewardAccountEvidenceStale) return;
            rewardAccountEvidenceStale = false;
            RefreshChipoList();
        }

        private void SetLiveRewardReadState(string state)
        {
            if (liveRewardReadState == state) return;
            liveRewardReadState = state;
            if (IsChipoSection) ShowChipoStatus();
        }

        private void ResetLiveRewardFrames()
        {
            rewardEpoch++;
            rewardNoticeGate.Reset();
        }

        private bool IsCurrentRewardGame(GameWindow attached)
        {
            return !closing && mapToolsReady && !scannerReading && !AccountActionRunning &&
                attached != null && attached == game && attached == rewardGame;
        }

        private async void ReadLiveRewardFrame()
        {
            if (rewardGame != game)
            {
                if (rewardGame != null && HasStandaloneScannerSelection) ShowCurrentScannerProgress();
                InvalidateLiveRewards();
                rewardGame = game;
                RefreshChipoList();
            }
            GameWindow attached = rewardGame;
            if (!IsCurrentRewardGame(attached) || resizing || windowsSuspended || !attached.IsForeground)
            {
                if (!rewardReadBusy) rewardNoticeGate.Reset();
                if (attached != null) SetLiveRewardReadState(scannerReading || AccountActionRunning ?
                    "图鉴读取期间暂停实时计数" : "实时计数等待前台游戏");
                return;
            }
            long now = AppClock.Now;
            if (rewardReadBusy || chipoCatalog == null || now < nextRewardAttempt) return;
            var catalog = chipoCatalog;
            int epoch = rewardEpoch;
            bool checkAccountScreen = now >= nextAccountScreenCheck;
            if (checkAccountScreen) nextAccountScreenCheck = now + 2000;
            rewardReadBusy = true;
            try
            {
                var frame = await Task.Run(() =>
                {
                    using (Bitmap bitmap = attached.CaptureVisibleClientForReward())
                    {
                        if (bitmap == null) return null;
                        ChipoRewardFrame regionFrame = ScreenText.ReadFieldRewardLayout(bitmap, catalog);
                        if (regionFrame.ProgressText || regionFrame.AccountMarker != null || !checkAccountScreen)
                            return regionFrame;
                        int width = Math.Max(1280, Math.Min(bitmap.Width, 1920));
                        if (width == bitmap.Width) return ScreenText.ReadFieldReward(bitmap, catalog);
                        using (var normalized = new Bitmap(bitmap, width, (int)Math.Round(bitmap.Height * (double)width / bitmap.Width)))
                            return ScreenText.ReadFieldReward(normalized, catalog);
                    }
                });
                if (epoch != rewardEpoch || !IsCurrentRewardGame(attached)) return;
                ApplyLiveRewardFrame(attached, frame, now);
            }
            catch (Exception error)
            {
                if (epoch == rewardEpoch && !closing) ReportLiveRewardFailure(error, saving: false);
            }
            finally { rewardReadBusy = false; }
        }

        internal void ApplyLiveRewardFrame(GameWindow attached, ChipoRewardFrame frame, long observedAt)
        {
            if (rewardGame != attached)
            {
                InvalidateLiveRewards();
                rewardGame = attached;
            }
            if (frame == null)
            {
                ResetLiveRewardFrames();
                candidateRewardAccount = null;
                candidateRewardAccountSamples = 0;
                SetLiveRewardReadState("实时计数暂未读到游戏窗口");
                return;
            }
            if (frame.AccountScreen)
            {
                InvalidateLiveRewards();
                if (HasStandaloneScannerSelection) ShowCurrentScannerProgress();
                RefreshChipoList();
                return;
            }
            if (liveRewardFailure != null && !liveRewardSaveFailed)
            {
                liveRewardFailure = null;
                if (IsChipoSection) ShowChipoStatus();
            }

            string marker = MapToolState.IsRewardAccount(frame.AccountMarker) ? frame.AccountMarker : null;
            if (marker != null && marker != rewardAccount)
            {
                if (rewardAccount != null)
                {
                    InvalidateLiveRewards();
                    rewardGame = attached;
                    RefreshChipoList();
                }
                if (marker != candidateRewardAccount)
                {
                    candidateRewardAccount = marker;
                    candidateRewardAccountSamples = 0;
                }
                if (++candidateRewardAccountSamples >= 3) ActivateRewardAccount(attached, marker, observedAt);
            }
            else
            {
                candidateRewardAccount = null;
                candidateRewardAccountSamples = 0;
            }
            if (marker != null && marker == rewardAccount) lastRewardAccountEvidence = observedAt;
            bool accountEvidenceStale = rewardAccount != null && (!lastRewardAccountEvidence.HasValue ||
                observedAt - lastRewardAccountEvidence.Value > ManualAccountEvidenceWindow);
            if (rewardAccountEvidenceStale != accountEvidenceStale)
            {
                rewardAccountEvidenceStale = accountEvidenceStale;
                RefreshChipoList();
            }

            ChipoRewardNotice notice = frame.Notice;
            if (!rewardNoticeGate.Observe(notice, frame.ProgressText))
            {
                if (frame.ProgressText) lastRewardEvidence = notice == null ?
                    "最近读到进度，物种或奖励未核实" : "最近读到一帧奖励，尚待双帧确认";
                SetLiveRewardReadState(lastRewardEvidence ?? "实时计数已读到游戏画面，等待奖励提示");
                return;
            }
            if (rewardSession == Guid.Empty) rewardSession = mapTools.BeginLiveRewardSession(rewardAccount);
            bool ownsReward = rewardAccount != null && lastRewardAccountEvidence.HasValue &&
                observedAt >= lastRewardAccountEvidence.Value && observedAt - lastRewardAccountEvidence.Value <= RewardAccountEvidenceWindow;
            bool leavingArchive = mapTools.ScannerAccount == null && !mapTools.HistoricalScannerSelected &&
                !HasStandaloneScannerSelection && scannerLoadedPath != null;
            try
            {
                if (!mapTools.TryRecordLiveReward(rewardSession, notice.Species, notice.Remaining, ownsReward)) return;
                if (leavingArchive) ClearScannerView();
                if (IsStandaloneCatalogRun) standaloneRewardOwnership[notice.Species.Id] = ownsReward;
                liveRewardFailure = null;
                liveRewardSaveFailed = false;
                failedRewardSpecies = failedRewardAccount = null;
                liveRewardStatus = (ownsReward ? "最近更新 " : "本会话到账 · ") + notice.Species.Name + " · 剩 " + notice.Remaining + " 次" +
                    (ownsReward ? "" : " · 账号待核对");
                lastRewardEvidence = null;
                RefreshChipoList();
            }
            catch (Exception error) { ReportLiveRewardFailure(error, saving: true, speciesId: notice.Species.Id,
                account: ownsReward ? rewardAccount : null); }
        }

        private void ReportLiveRewardFailure(Exception error, bool saving, string speciesId = null, string account = null)
        {
            Trace.TraceWarning("实时奖励读取或保存失败。{0}", error.GetBaseException().Message);
            ResetLiveRewardFrames();
            nextRewardAttempt = AppClock.Now + 10000;
            if (saving)
            {
                liveRewardSaveFailed = true;
                failedRewardSpecies = speciesId;
                failedRewardAccount = account;
            }
            liveRewardFailure = liveRewardSaveFailed ? "实时奖励保存失败，等待下一条到账提示校正。" : "实时奖励读取失败，稍后重试。";
            if (IsChipoSection) ShowChipoStatus();
        }


        private bool IsCurrentChipoAccountVerified { get { return rewardGame == game && rewardAccount != null; } }

        internal bool CanEditManualChipoProgress { get { return !IsCurrentChipoAccountVerified || !rewardAccountEvidenceStale; } }

        private void ClearCorrectedRewardFailure(string account, IDictionary<string, ScannedChipo> records)
        {
            if (account == null || account != failedRewardAccount || failedRewardSpecies == null ||
                !records.ContainsKey(failedRewardSpecies)) return;
            liveRewardSaveFailed = false;
            liveRewardFailure = null;
            liveRewardStatus = null;
            failedRewardSpecies = failedRewardAccount = null;
        }

        private bool IsHistoricalScannerProgress
        {
            get
            {
                return scannerLoadedPath != null && !mapTools.ScannerIsCurrentRun &&
                    (mapTools.HistoricalScannerSelected || !IsCurrentChipoAccountVerified);
            }
        }

        private bool HasStandaloneScannerSelection
        {
            get { return mapTools.ScannerIsCurrentRun && mapTools.ScannerAccount == null; }
        }

        private bool IsStandaloneCatalogRun
        {
            get
            {
                return HasStandaloneScannerSelection && (standaloneScanRewardAccount == null ||
                    !IsCurrentChipoAccountVerified || standaloneScanRewardAccount == rewardAccount);
            }
        }

        private bool CanReturnToCurrentChipoProgress
        {
            get { return mapToolsReady && !scannerReading && !AccountActionRunning && (IsHistoricalScannerProgress || HasStandaloneScannerSelection); }
        }

        private void ReturnToCurrentChipoProgress()
        {
            if (CanReturnToCurrentChipoProgress) ShowCurrentScannerProgress();
        }

        private void ShowCurrentScannerProgress()
        {
            try
            {
                mapTools.ReturnToCurrentScannerProgress();
                ClearScannerView();
            }
            catch (Exception error) { scannerProblem = "恢复当前账号图鉴失败。" + error.GetBaseException().Message; }
            RefreshChipoList();
        }

        private void ClearScannerView()
        {
            scannerPath = scannerLoadedPath = null;
            scannerProgress = new Dictionary<string, ScannedChipo>(StringComparer.Ordinal);
            scannerProblem = null;
            standaloneScanRewardAccount = null;
            standaloneRewardOwnership.Clear();
        }

        private string ScannerSourceDescription
        {
            get
            {
                if (IsHistoricalScannerProgress) return "正在显示历史图鉴档案";
                if (IsStandaloneCatalogRun) return "本轮图鉴扫描 · 账号未确认，独立显示";
                if (mapTools.ScannerAccount != null && !IsCurrentChipoAccountVerified) return "已保存图鉴进度 · 账号待核对";
                return null;
            }
        }

        private ScannedChipo DisplayCatalogChipoScan(ChipoSpecies species)
        {
            if (!IsHistoricalScannerProgress && !IsStandaloneCatalogRun)
            {
                if (IsCurrentChipoAccountVerified) return mapTools.AccountScanProgress(rewardAccount, species);
                if (mapTools.ScannerAccount != null) return null;
            }
            ScannedChipo record;
            return scannerProgress.TryGetValue(species.Id, out record) ? record : null;
        }

        private bool HasUnverifiedChipoScan(ChipoSpecies species)
        {
            return !IsCurrentChipoAccountVerified && mapTools.HasSavedAccountScan(species.Id);
        }

        private int? DisplayManualChipoCount(ChipoSpecies species)
        {
            if (IsHistoricalScannerProgress || IsStandaloneCatalogRun ||
                (!IsCurrentChipoAccountVerified && mapTools.ScannerAccount != null)) return null;
            return mapTools.Caught(species.Id);
        }

        private int? UnverifiedManualChipoCount(ChipoSpecies species) { return mapTools.UnverifiedCaught(species.Id); }

        private void SaveManualChipoCount(ChipoSpecies species, int? count)
        {
            if (!CanEditManualChipoProgress) throw new InvalidOperationException("请先回到游戏，等待账号重新核实。");
            mapTools.SetCaught(species.Id, count);
        }

        internal ScannedChipo DisplayPendingSessionChipoReward(ChipoSpecies species)
        {
            return CanDisplayLiveReward(species, accountOwned: false) ?
                mapTools.PendingSessionLiveReward(rewardSession, species) : null;
        }

        private ScannedChipo DisplayLiveReward(ChipoSpecies species)
        {
            return CanDisplayLiveReward(species, accountOwned: true) &&
                (IsCurrentChipoAccountVerified || mapTools.ScannerAccount == null) ? mapTools.LiveRewardProgress(rewardSession, species) : null;
        }

        private bool CanDisplayLiveReward(ChipoSpecies species, bool accountOwned)
        {
            bool latestOwnership;
            return rewardGame == game && !IsHistoricalScannerProgress &&
                (!IsStandaloneCatalogRun || (standaloneRewardOwnership.TryGetValue(species.Id, out latestOwnership) &&
                    latestOwnership == accountOwned));
        }
    }
}

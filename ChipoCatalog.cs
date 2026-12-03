using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;
using JsonObject = System.Collections.Generic.Dictionary<string, object>;

namespace StarbondMap
{
    internal static class ChipoSpawnStory
    {
        internal static string KnownCondition(string appearance)
        {
            switch (appearance)
            {
                case "2007#106013": return "狼的指引";
                case "2007#106015": return "迫近的阴影";
                case "2007#108016": return "森与雾之庭";
                case "12045#102035#21": return "风暴阴霾之下";
                default: return null;
            }
        }

        internal static string Describe(ChipoSpecies species, WikiPoint point, MainStoryProgress currentStory)
        {
            if (species == null) return null;
            string quest = point != null && point.ChipoIds.Contains(species.Id) ? point.ChipoStoryCondition : null;
            if (quest != null)
            {
                return currentStory != null && currentStory.Title == quest ?
                    "此点关联当前主线《" + quest + "》，开放步骤待核对" :
                    "此点关联主线《" + quest + "》，开放步骤待核对";
            }
            if (species.Id == "500537") return "丰饶谷地挑战需推进弗利斯主线，具体任务待核对";
            if (species.Id == "500364") return "融冬湖挑战需推进主线，具体任务待核对";
            return null;
        }
    }

    internal sealed class ChipoSpecies
    {
        internal readonly string Id, Name, Number;
        internal readonly string[] Regions, SpawnRegions;
        internal readonly int RewardGoal;
        internal readonly ILookup<string, string> Habitats;
        private readonly int order;

        private ChipoSpecies(string id, string name, string number, string[] regions, string[] spawnRegions, int reward, ILookup<string, string> habitats)
        {
            Id = id; Name = name; Number = number; Regions = regions;
            SpawnRegions = spawnRegions;
            RewardGoal = reward; Habitats = habitats;
            order = int.Parse(number.TrimEnd('A', 'B', 'C'), CultureInfo.InvariantCulture);
        }

        internal static bool IsId(string id)
        {
            return id != null && id.Length == 6 && id.All(value => value >= '0' && value <= '9');
        }

        internal static ChipoSpecies[] ParseCatalog(JsonObject root)
        {
            if (JsonFields.String(root, "schemaVersion") != "starbond-chipo-catalog/1" ||
                JsonFields.String(root, "sourcePackageVersion") != WikiClient.Version)
                throw new InvalidDataException("奇波图鉴格式不符。");
            var ids = new HashSet<string>(StringComparer.Ordinal);
            var numbers = new HashSet<string>(StringComparer.Ordinal);
            var species = new List<ChipoSpecies>();
            foreach (object value in JsonFields.Array(root, "items"))
            {
                JsonObject entry = JsonFields.AsObject(value, "奇波条目");
                string id = JsonFields.String(entry, "id"), number = JsonFields.String(entry, "number");
                int reward = JsonFields.Integer(entry, "rewardGoal");
                if (!IsId(id) || !ids.Add(id) || !Regex.IsMatch(number, @"^[0-9]{1,3}[ABC]?$") || !numbers.Add(number) ||
                    (reward != 0 && reward != MapToolState.RewardGoal))
                    throw new InvalidDataException("奇波编号或星结次数不符。");
                string[] regions = JsonFields.Array(entry, "regions").Select(region => region as string).ToArray();
                string[] spawns = JsonFields.Array(entry, "spawnRegions").Select(region => region as string).ToArray();
                var habitats = JsonFields.Array(entry, "habitats").Select(site => JsonFields.AsObject(site, "图鉴栖息地"))
                    .ToLookup(site => JsonFields.String(site, "map"), site => JsonFields.String(site, "anchor"), StringComparer.Ordinal);
                if (regions.Concat(spawns).Any(region => !WikiClient.MapIds.Contains(region)) ||
                    habitats.Any(group => !regions.Contains(group.Key) || group.Any(anchor => !anchor.StartsWith(TeleportAnchor.LandingPrefix))))
                    throw new InvalidDataException("奇波地区或栖息地锚点不符。");
                species.Add(new ChipoSpecies(id, JsonFields.String(entry, "name"), number, regions, spawns, reward, habitats));
            }
            if (species.Count == 0) throw new InvalidDataException("奇波图鉴没有可用记录。");
            return species.OrderBy(entry => entry.order).ThenBy(entry => entry.Number, StringComparer.Ordinal).ToArray();
        }

        internal string Label { get { return "No." + Number + " " + Name; } }
        internal bool InRegion(string map) { return Regions.Contains(map) || SpawnRegions.Contains(map); }
    }

    internal sealed class MapToolState
    {
        internal const int NoReward = -1, RewardGoal = 5;
        private const string LegacySchema = "starbond-map-tools/1", AccountSchema = "starbond-map-tools/2";
        private const int MaxBytes = 128 * 1024;
        private readonly string path;
        private Dictionary<string, int> catches = new Dictionary<string, int>(StringComparer.Ordinal);
        private Guid liveRewardSession;
        private Dictionary<string, int> liveRewardCounts = new Dictionary<string, int>(StringComparer.Ordinal);
        private Guid activeRewardSession;
        private string activeRewardAccount;
        private bool usesAccountSchema;
        private Dictionary<string, Dictionary<string, int>> accountScans = NewAccountRecords();
        private Dictionary<string, Dictionary<string, int>> accountLiveRewards = NewAccountRecords();
        private Dictionary<string, Dictionary<string, int>> accountManualCounts = NewAccountRecords();
        private HashSet<string> aerial = new HashSet<string>(StringComparer.Ordinal);
        private HashSet<string> favoriteChipos = new HashSet<string>(StringComparer.Ordinal);
        internal int? StarLevel { get; private set; }
        internal int? HomeLevel { get; private set; }
        internal MainStoryProgress MainStory { get; private set; }
        internal string ScannerPath { get; private set; }
        internal string ScannerAccount { get; private set; }
        internal bool ScannerIsCurrentRun { get; private set; }
        internal bool HistoricalScannerSelected { get; private set; }
        private Keys legacyEncounterHotkey = EncounterShortcut.Default;
        internal Keys GuideHotkey { get; private set; }

        internal MapToolState(string path)
        {
            this.path = path;
            GuideHotkey = EncounterShortcut.DefaultChipo;
        }

        internal void Load()
        {
            if (!File.Exists(path)) return;
            JsonObject root;
            using (var stream = File.OpenRead(path)) root = JsonFields.Parse(WikiClient.ReadLimited(stream, MaxBytes, CancellationToken.None));
            string schema = JsonFields.String(root, "schemaVersion");
            if ((schema != LegacySchema && schema != AccountSchema) || JsonFields.String(root, "sourcePackageVersion") != WikiClient.Version)
                throw new InvalidDataException("图鉴或空中点位记录的版本不符。");
            usesAccountSchema = schema == AccountSchema;
            JsonObject stored = JsonFields.Object(root, "catches");
            var counts = new Dictionary<string, int>(StringComparer.Ordinal);
            foreach (string id in stored.Keys)
            {
                int value = JsonFields.Integer(stored, id);
                if (!ChipoSpecies.IsId(id) || value < NoReward || value > RewardGoal) throw new InvalidDataException("星结进度无效。");
                counts.Add(id, value);
            }
            var locations = new HashSet<string>(StringComparer.Ordinal);
            foreach (object value in JsonFields.Array(root, "aerial"))
            {
                string key = value as string;
                if (string.IsNullOrWhiteSpace(key) || key.Length > 340 || key.Any(char.IsControl)) throw new InvalidDataException("空中点位键无效。");
                locations.Add(key);
            }
            var favorites = new HashSet<string>(StringComparer.Ordinal);
            foreach (object value in JsonFields.OptionalArray(root, "favoriteChipos"))
            {
                string id = value as string;
                if (ChipoSpecies.IsId(id)) favorites.Add(id);
                else System.Diagnostics.Trace.TraceWarning("跳过无效的奇波收藏编号。");
            }
            int? stars = LoadLevel(root, "starLevel"), home = LoadLevel(root, "homeLevel");
            string title = JsonFields.OptionalString(root, "mainStoryTitle");
            string objective = JsonFields.OptionalString(root, "mainStoryObjective");
            if (title != null && (!IsStoryText(title) || (objective != null && !IsStoryText(objective))))
                throw new InvalidDataException("主线记录无效。");
            Keys legacyHotkey = EncounterShortcut.Default;
            object savedHotkey;
            if (root.TryGetValue("encounterHotkey", out savedHotkey))
            {
                if (savedHotkey is int && EncounterShortcut.IsValid((Keys)(int)savedHotkey))
                    legacyHotkey = (Keys)(int)savedHotkey;
                else System.Diagnostics.Trace.TraceWarning("旧版奇遇快捷键无效。");
            }
            Keys hotkey = legacyHotkey == EncounterShortcut.Default ? EncounterShortcut.DefaultChipo : legacyHotkey;
            bool sharedSetting = root.TryGetValue("guideHotkey", out savedHotkey);
            if (sharedSetting || root.TryGetValue("chipoHotkey", out savedHotkey))
            {
                if (savedHotkey is int && EncounterShortcut.IsValid((Keys)(int)savedHotkey, true))
                {
                    var candidate = (Keys)(int)savedHotkey;
                    // 旧版会自动写入默认 F7，新设置则允许明确选用 F7 覆盖旧值。
                    if (sharedSetting || candidate != EncounterShortcut.DefaultChipo) hotkey = candidate;
                }
                else System.Diagnostics.Trace.TraceWarning("点位完成快捷键无效，已使用可用的旧设置或默认值。");
            }
            catches = counts;
            aerial = locations;
            favoriteChipos = favorites;
            StarLevel = stars;
            HomeLevel = home;
            MainStory = title == null ? null : new MainStoryProgress(title, objective);
            ScannerPath = JsonFields.OptionalString(root, "scannerPath");
            ScannerIsCurrentRun = ReadFlag(root, "scannerIsCurrentRun") && ScannerPath != null;
            HistoricalScannerSelected = !ScannerIsCurrentRun && ReadFlag(root, "historicalScannerSelected") && ScannerPath != null;
            string scannerAccount = JsonFields.OptionalString(root, "scannerAccount");
            ScannerAccount = ScannerIsCurrentRun && IsRewardAccount(scannerAccount) ? scannerAccount : null;
            accountScans = ReadAccountRecords(root, "accountScans", ScannerProgress.StoredNoReward, RewardGoal);
            accountLiveRewards = ReadAccountRecords(root, "accountLiveRewards", 1, RewardGoal);
            accountManualCounts = ReadAccountRecords(root, "accountManualCounts", NoReward, RewardGoal);
            legacyEncounterHotkey = legacyHotkey;
            GuideHotkey = hotkey;
            Guid session;
            var live = new Dictionary<string, int>(StringComparer.Ordinal);
            object valueFromDisk;
            if (Guid.TryParseExact(JsonFields.OptionalString(root, "liveRewardSession"), "N", out session) &&
                session != Guid.Empty && root.TryGetValue("liveRewardCounts", out valueFromDisk))
            {
                var saved = valueFromDisk as JsonObject;
                if (saved != null && saved.All(pair => ChipoSpecies.IsId(pair.Key) && pair.Value is int &&
                    (int)pair.Value > 0 && (int)pair.Value <= RewardGoal))
                    live = saved.ToDictionary(pair => pair.Key, pair => (int)pair.Value, StringComparer.Ordinal);
            }
            liveRewardSession = live.Count == 0 ? Guid.Empty : session;
            liveRewardCounts = live;
            string account = JsonFields.OptionalString(root, "liveRewardAccount");
            if (live.Count != 0 && IsRewardAccount(account))
            {
                if (!accountLiveRewards.ContainsKey(account)) accountLiveRewards[account] = live;
                liveRewardCounts = new Dictionary<string, int>(StringComparer.Ordinal);
                liveRewardSession = Guid.Empty;
            }
            EndLiveRewardSession();
        }

        private static bool ReadFlag(JsonObject root, string key)
        {
            object value;
            return root.TryGetValue(key, out value) && value is bool && (bool)value;
        }

        private static Dictionary<string, Dictionary<string, int>> NewAccountRecords()
        {
            return new Dictionary<string, Dictionary<string, int>>(StringComparer.Ordinal);
        }

        private static Dictionary<string, Dictionary<string, int>> ReadAccountRecords(JsonObject root, string key, int min, int max)
        {
            var records = NewAccountRecords();
            var accounts = JsonFields.OptionalObject(root, key);
            if (accounts == null) return records;
            foreach (var account in accounts)
            {
                var entries = account.Value as JsonObject;
                if (!IsRewardAccount(account.Key) || entries == null) continue;
                records[account.Key] = entries.Where(pair => ChipoSpecies.IsId(pair.Key) && pair.Value is int &&
                    (int)pair.Value >= min && (int)pair.Value <= max)
                    .ToDictionary(pair => pair.Key, pair => (int)pair.Value, StringComparer.Ordinal);
            }
            return records;
        }

        private static Dictionary<string, int> AccountEntries(Dictionary<string, Dictionary<string, int>> records, string account)
        {
            Dictionary<string, int> entries;
            return account != null && records.TryGetValue(account, out entries) ? entries : null;
        }

        private static Dictionary<string, int> CopyEntries(Dictionary<string, Dictionary<string, int>> records, string account)
        {
            var entries = AccountEntries(records, account);
            return entries == null ? new Dictionary<string, int>(StringComparer.Ordinal) :
                new Dictionary<string, int>(entries, StringComparer.Ordinal);
        }

        private static Dictionary<string, Dictionary<string, int>> WithAccountEntries(
            Dictionary<string, Dictionary<string, int>> records, string account, Dictionary<string, int> entries)
        {
            var next = new Dictionary<string, Dictionary<string, int>>(records, StringComparer.Ordinal);
            if (entries.Count == 0) next.Remove(account);
            else next[account] = entries;
            return next;
        }

        internal int? Caught(string id)
        {
            return ReadCount(activeRewardAccount == null ? catches : AccountEntries(accountManualCounts, activeRewardAccount), id);
        }

        internal int? UnverifiedCaught(string id) { return ReadCount(catches, id); }

        private static int? ReadCount(Dictionary<string, int> counts, string id)
        {
            int value;
            return counts != null && counts.TryGetValue(id, out value) ? (int?)value : null;
        }

        internal void SetCaught(string id, int? count)
        {
            if (!ChipoSpecies.IsId(id) || count < NoReward || count > RewardGoal) throw new ArgumentOutOfRangeException("count");
            if (activeRewardAccount != null)
            {
                var entries = CopyEntries(accountManualCounts, activeRewardAccount);
                if (count.HasValue) entries[id] = count.Value; else entries.Remove(id);
                var previous = accountManualCounts;
                accountManualCounts = WithAccountEntries(previous, activeRewardAccount, entries);
                try { Save(catches, aerial, StarLevel, HomeLevel, MainStory); }
                catch { accountManualCounts = previous; throw; }
                return;
            }
            var next = new Dictionary<string, int>(catches, StringComparer.Ordinal);
            if (count.HasValue) next[id] = count.Value; else next.Remove(id);
            Save(next, aerial, StarLevel, HomeLevel, MainStory);
            catches = next;
        }

        internal ScannedChipo LiveRewardProgress(Guid session, ChipoSpecies species)
        {
            if (session == Guid.Empty || session != activeRewardSession) return null;
            return ReadLiveRewardProgress(session, activeRewardAccount, species);
        }

        internal ScannedChipo PendingSessionLiveReward(Guid session, ChipoSpecies species)
        {
            return session != Guid.Empty && session == activeRewardSession ? ReadLiveRewardProgress(session, null, species) : null;
        }

        private ScannedChipo ReadLiveRewardProgress(Guid session, string account, ChipoSpecies species)
        {
            int? caught = ReadCount(account == null ? (session == liveRewardSession ? liveRewardCounts : null) :
                AccountEntries(accountLiveRewards, account), species.Id);
            if (!caught.HasValue || caught > species.RewardGoal) return null;
            int remaining = species.RewardGoal - caught.Value;
            return ScannerProgress.Create(species, remaining == 0 ? "completed" : "remaining", remaining);
        }

        internal static bool IsRewardAccount(string account)
        {
            return account != null && account.Length == 64 && account.All(Uri.IsHexDigit);
        }

        internal Guid BeginLiveRewardSession(string verifiedAccount = null)
        {
            if (verifiedAccount != null && !IsRewardAccount(verifiedAccount))
                throw new ArgumentException("实时奖励账号标记无效。", "verifiedAccount");
            activeRewardAccount = verifiedAccount;
            activeRewardSession = Guid.NewGuid();
            return activeRewardSession;
        }

        internal bool TryVerifyLiveRewardSession(Guid session, string account)
        {
            if (session == Guid.Empty || session != activeRewardSession || activeRewardAccount != null || !IsRewardAccount(account))
                return false;
            activeRewardAccount = account;
            return true;
        }

        internal void EndLiveRewardSession()
        {
            activeRewardSession = Guid.Empty;
            activeRewardAccount = null;
        }

        internal bool HasUnverifiedLiveReward(string speciesId)
        {
            return (activeRewardSession != Guid.Empty && activeRewardSession == liveRewardSession && liveRewardCounts.ContainsKey(speciesId)) ||
                (activeRewardAccount == null && accountLiveRewards.Values.Any(entries => entries.ContainsKey(speciesId)));
        }

        // 来自野外到账提示的绝对进度，同一会话里只接收更少的剩余次数。
        internal bool TryRecordLiveReward(Guid session, ChipoSpecies species, int? confirmedRemaining, bool associateWithAccount = true)
        {
            if (session == Guid.Empty || session != activeRewardSession || !confirmedRemaining.HasValue ||
                confirmedRemaining < 0 || confirmedRemaining >= species.RewardGoal) return false;
            string account = associateWithAccount ? activeRewardAccount : null;
            ScannedChipo current = ReadLiveRewardProgress(session, account, species);
            if (current != null && confirmedRemaining >= current.Remaining) return false;
            var previousByAccount = accountLiveRewards;
            Guid previousSession = liveRewardSession;
            var previousCounts = liveRewardCounts;
            if (account != null)
            {
                ScannedChipo scanned = AccountScanProgress(account, species);
                if (scanned != null && scanned.Remaining.HasValue && confirmedRemaining >= scanned.Remaining) return false;
                var entries = CopyEntries(accountLiveRewards, account);
                entries[species.Id] = species.RewardGoal - confirmedRemaining.Value;
                accountLiveRewards = WithAccountEntries(accountLiveRewards, account, entries);
            }
            else
            {
                liveRewardCounts = session == liveRewardSession ? new Dictionary<string, int>(liveRewardCounts, StringComparer.Ordinal) :
                    new Dictionary<string, int>(StringComparer.Ordinal);
                liveRewardCounts[species.Id] = species.RewardGoal - confirmedRemaining.Value;
                liveRewardSession = session;
            }

            string previousPath = ScannerPath;
            bool previousRun = ScannerIsCurrentRun;
            if (ScannerAccount == null && !HistoricalScannerSelected && !ScannerIsCurrentRun)
            {
                ScannerPath = null;
                ScannerIsCurrentRun = false;
            }
            try { Save(catches, aerial, StarLevel, HomeLevel, MainStory); }
            catch
            {
                accountLiveRewards = previousByAccount;
                liveRewardSession = previousSession;
                liveRewardCounts = previousCounts;
                ScannerPath = previousPath;
                ScannerIsCurrentRun = previousRun;
                throw;
            }
            return true;
        }


        internal bool IsAerial(string map, string id) { return aerial.Contains(map + "/" + id); }

        internal void SetAerial(string map, string id, bool value)
        {
            var next = new HashSet<string>(aerial, StringComparer.Ordinal);
            if (value) next.Add(map + "/" + id); else next.Remove(map + "/" + id);
            Save(catches, next, StarLevel, HomeLevel, MainStory);
            aerial = next;
        }

        internal static bool IsLevel(int? value) { return !value.HasValue || (value >= 1 && value <= 999); }

        private static int? LoadLevel(JsonObject root, string key)
        {
            object value;
            if (!root.TryGetValue(key, out value) || value == null) return null;
            int level = JsonFields.Integer(root, key);
            if (!IsLevel(level)) throw new InvalidDataException("等级记录超出范围。");
            return level;
        }

        internal void SetLevels(int? stars, int? home)
        {
            SaveAccount(stars, home, MainStory);
        }

        internal void UpdateAccount(int? stars, int? home, MainStoryProgress story)
        {
            if (story != null && story.Objective == null && MainStory != null && story.Title == MainStory.Title)
                story = new MainStoryProgress(story.Title, MainStory.Objective, story.Image);
            SaveAccount(stars ?? StarLevel, home ?? HomeLevel, story ?? MainStory);
        }

        private void SaveAccount(int? stars, int? home, MainStoryProgress story)
        {
            if (!IsLevel(stars) || !IsLevel(home)) throw new ArgumentOutOfRangeException("levels");
            if (story != null && (!IsStoryText(story.Title) || (story.Objective != null && !IsStoryText(story.Objective))))
                throw new ArgumentException("主线结果无效。", "story");
            Save(catches, aerial, stars, home, story);
            StarLevel = stars;
            HomeLevel = home;
            MainStory = story;
        }

        private static bool IsStoryText(string text)
        {
            return !string.IsNullOrWhiteSpace(text) && text.Length <= 160 && !text.Any(char.IsControl);
        }

        internal string NewScannerPath()
        {
            return Path.Combine(ScannerArchiveFolder, "星结扫描-" + DateTime.Now.ToString("yyyyMMdd-HHmmss") + "-" +
                Guid.NewGuid().ToString("N") + ".sqlite3");
        }

        internal string ScannerArchiveFolder { get { return Path.Combine(Path.GetDirectoryName(path), "图鉴扫描"); } }

        internal void SetScannerPath(string file)
        {
            SaveScannerSelection(file, false, null, accountScans, accountLiveRewards, accountManualCounts);
            EndLiveRewardSession();
        }

        internal ScannedChipo AccountScanProgress(string account, ChipoSpecies species)
        {
            int? value = ReadCount(AccountEntries(accountScans, account), species.Id);
            return value.HasValue ? ScannerProgress.Decode(species, value.Value) : null;
        }

        internal bool HasSavedAccountScan(string speciesId)
        {
            return accountScans.Values.Any(entries => entries.ContainsKey(speciesId));
        }

        internal void ReturnToCurrentScannerProgress()
        {
            SaveScannerSelection(null, false, null, accountScans, accountLiveRewards, accountManualCounts);
        }

        internal void ApplyCatalogScan(string file, string verifiedAccount, ChipoSpecies[] catalog,
            IDictionary<string, ScannedChipo> records, CancellationToken stop = default(CancellationToken))
        {
            stop.ThrowIfCancellationRequested();
            var nextScans = accountScans;
            var nextLive = accountLiveRewards;
            var nextManual = accountManualCounts;
            if (verifiedAccount != null)
            {
                if (!IsRewardAccount(verifiedAccount)) throw new ArgumentException("图鉴扫描账号标记无效。", "verifiedAccount");
                var species = catalog.ToDictionary(entry => entry.Id, StringComparer.Ordinal);
                var scans = CopyEntries(accountScans, verifiedAccount);
                var live = CopyEntries(accountLiveRewards, verifiedAccount);
                var manual = CopyEntries(accountManualCounts, verifiedAccount);
                foreach (var row in records)
                {
                    ChipoSpecies entry;
                    ScannedChipo result = row.Value;
                    if (!species.TryGetValue(row.Key, out entry) || result == null ||
                        ScannerProgress.Create(entry, result.Status, result.Remaining) == null)
                        throw new InvalidDataException("扫描结果包含无效的奇波条目或星结状态。");
                    scans[entry.Id] = ScannerProgress.Encode(result);
                    live.Remove(entry.Id);
                    manual.Remove(entry.Id);
                }
                nextScans = WithAccountEntries(accountScans, verifiedAccount, scans);
                nextLive = WithAccountEntries(accountLiveRewards, verifiedAccount, live);
                nextManual = WithAccountEntries(accountManualCounts, verifiedAccount, manual);
            }
            stop.ThrowIfCancellationRequested();
            SaveScannerSelection(file, true, verifiedAccount, nextScans, nextLive, nextManual);
        }

        private void SaveScannerSelection(string file, bool currentRun, string account,
            Dictionary<string, Dictionary<string, int>> scans, Dictionary<string, Dictionary<string, int>> live,
            Dictionary<string, Dictionary<string, int>> manual)
        {
            string previousPath = ScannerPath, previousAccount = ScannerAccount;
            bool previousRun = ScannerIsCurrentRun, previouslyHistorical = HistoricalScannerSelected;
            var previousScans = accountScans;
            var previousLive = accountLiveRewards;
            var previousManual = accountManualCounts;
            ScannerPath = file == null ? null : Path.GetFullPath(file);
            ScannerAccount = account;
            ScannerIsCurrentRun = currentRun;
            HistoricalScannerSelected = !currentRun && file != null;
            accountScans = scans;
            accountLiveRewards = live;
            accountManualCounts = manual;
            try { Save(catches, aerial, StarLevel, HomeLevel, MainStory); }
            catch
            {
                ScannerPath = previousPath;
                ScannerAccount = previousAccount;
                ScannerIsCurrentRun = previousRun;
                HistoricalScannerSelected = previouslyHistorical;
                accountScans = previousScans;
                accountLiveRewards = previousLive;
                accountManualCounts = previousManual;
                throw;
            }
        }

        internal bool IsFavoriteChipo(string id) { return favoriteChipos.Contains(id); }

        internal void ToggleFavoriteChipo(string id)
        {
            if (!ChipoSpecies.IsId(id)) throw new ArgumentException("奇波编号无效。", "id");
            bool added = favoriteChipos.Add(id);
            if (!added) favoriteChipos.Remove(id);
            try { Save(catches, aerial, StarLevel, HomeLevel, MainStory); }
            catch
            {
                if (added) favoriteChipos.Remove(id); else favoriteChipos.Add(id);
                throw;
            }
        }

        internal void SetGuideHotkey(Keys hotkey)
        {
            if (!EncounterShortcut.IsValid(hotkey, true)) throw new ArgumentOutOfRangeException("hotkey");
            Keys previous = GuideHotkey;
            GuideHotkey = hotkey;
            try { Save(catches, aerial, StarLevel, HomeLevel, MainStory); }
            catch { GuideHotkey = previous; throw; }
        }

        internal static string DescribeCatch(int? count)
        {
            if (!count.HasValue) return "进度未记录";
            if (count.Value == NoReward) return "无星结奖励";
            if (count.Value == 0) return "已计 0 次 · 剩 5 次";
            if (count.Value == RewardGoal) return "5/5 · 次数已满";
            return string.Format("{0}/5 · 差 {1} 只", count.Value, RewardGoal - count.Value);
        }

        private void Save(Dictionary<string, int> counts, HashSet<string> locations, int? stars, int? home, MainStoryProgress story)
        {
            bool accountSchema = usesAccountSchema || ScannerIsCurrentRun || HistoricalScannerSelected ||
                accountScans.Count != 0 || accountLiveRewards.Count != 0 || accountManualCounts.Count != 0;
            string json = JsonFields.Serializer().Serialize(new
            {
                schemaVersion = accountSchema ? AccountSchema : LegacySchema, sourcePackageVersion = WikiClient.Version, catches = counts,
                aerial = locations.OrderBy(value => value, StringComparer.Ordinal).ToArray(),
                favoriteChipos = favoriteChipos.OrderBy(value => value, StringComparer.Ordinal).ToArray(),
                starLevel = stars, homeLevel = home, scannerPath = ScannerPath,
                encounterHotkey = (int)legacyEncounterHotkey, chipoHotkey = (int)GuideHotkey, guideHotkey = (int)GuideHotkey,
                mainStoryTitle = story == null ? null : story.Title, mainStoryObjective = story == null ? null : story.Objective,
                liveRewardSession = liveRewardSession == Guid.Empty ? null : liveRewardSession.ToString("N"),
                liveRewardCounts = liveRewardCounts, scannerAccount = ScannerAccount,
                scannerIsCurrentRun = ScannerIsCurrentRun, historicalScannerSelected = HistoricalScannerSelected,
                accountScans = accountScans, accountLiveRewards = accountLiveRewards, accountManualCounts = accountManualCounts
            });
            byte[] bytes = new UTF8Encoding(false).GetBytes(json);
            if (bytes.Length > MaxBytes) throw new IOException("图鉴和空中点位记录超过大小限制。");
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            string temp = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                using (var file = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                {
                    file.Write(bytes, 0, bytes.Length);
                    file.Flush(true);
                }
                if (File.Exists(path)) File.Replace(temp, path, null); else File.Move(temp, path);
                usesAccountSchema = accountSchema;
            }
            finally { if (File.Exists(temp)) File.Delete(temp); }
        }
    }
}

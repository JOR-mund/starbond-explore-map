using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using JsonObject = System.Collections.Generic.Dictionary<string, object>;

namespace StarbondMap
{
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
        private const string Schema = "starbond-map-tools/1";
        private const int MaxBytes = 128 * 1024;
        private readonly string path;
        private Dictionary<string, int> catches = new Dictionary<string, int>(StringComparer.Ordinal);
        private HashSet<string> aerial = new HashSet<string>(StringComparer.Ordinal);
        internal int? StarLevel { get; private set; }
        internal int? HomeLevel { get; private set; }
        internal MainStoryProgress MainStory { get; private set; }
        internal string ScannerPath { get; private set; }

        internal MapToolState(string path) { this.path = path; }

        internal void Load()
        {
            if (!File.Exists(path)) return;
            JsonObject root;
            using (var stream = File.OpenRead(path)) root = JsonFields.Parse(WikiClient.ReadLimited(stream, MaxBytes, CancellationToken.None));
            if (JsonFields.String(root, "schemaVersion") != Schema || JsonFields.String(root, "sourcePackageVersion") != WikiClient.Version)
                throw new InvalidDataException("图鉴或空中点位记录的版本不符。");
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
            int? stars = LoadLevel(root, "starLevel"), home = LoadLevel(root, "homeLevel");
            string title = JsonFields.OptionalString(root, "mainStoryTitle");
            string objective = JsonFields.OptionalString(root, "mainStoryObjective");
            if (title != null && (!IsStoryText(title) || (objective != null && !IsStoryText(objective))))
                throw new InvalidDataException("主线记录无效。");
            catches = counts;
            aerial = locations;
            StarLevel = stars;
            HomeLevel = home;
            MainStory = title == null ? null : new MainStoryProgress(title, objective);
            ScannerPath = JsonFields.OptionalString(root, "scannerPath");
        }

        internal int? Caught(string id)
        {
            int value;
            return catches.TryGetValue(id, out value) ? (int?)value : null;
        }

        internal void SetCaught(string id, int? count)
        {
            if (!ChipoSpecies.IsId(id) || count < NoReward || count > RewardGoal) throw new ArgumentOutOfRangeException("count");
            var next = new Dictionary<string, int>(catches, StringComparer.Ordinal);
            if (count.HasValue) next[id] = count.Value; else next.Remove(id);
            Save(next, aerial, StarLevel, HomeLevel, MainStory);
            catches = next;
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
            string folder = Path.Combine(Path.GetDirectoryName(path), "图鉴扫描");
            return Path.Combine(folder, "星结扫描-" + DateTime.Now.ToString("yyyyMMdd-HHmmss") + "-" +
                Guid.NewGuid().ToString("N") + ".sqlite3");
        }

        internal void SetScannerPath(string file)
        {
            string previous = ScannerPath;
            ScannerPath = Path.GetFullPath(file);
            try { Save(catches, aerial, StarLevel, HomeLevel, MainStory); }
            catch { ScannerPath = previous; throw; }
        }

        internal static string DescribeCatch(int? count)
        {
            if (!count.HasValue) return "进度未记录";
            if (count.Value == NoReward) return "无星结奖励";
            if (count.Value == 0) return "未捕捉 · 差 5 只";
            if (count.Value == RewardGoal) return "5/5 · 次数已满";
            return string.Format("{0}/5 · 差 {1} 只", count.Value, RewardGoal - count.Value);
        }

        private void Save(Dictionary<string, int> counts, HashSet<string> locations, int? stars, int? home, MainStoryProgress story)
        {
            string json = JsonFields.Serializer().Serialize(new
            {
                schemaVersion = Schema, sourcePackageVersion = WikiClient.Version, catches = counts,
                aerial = locations.OrderBy(value => value, StringComparer.Ordinal).ToArray(),
                starLevel = stars, homeLevel = home, scannerPath = ScannerPath,
                mainStoryTitle = story == null ? null : story.Title, mainStoryObjective = story == null ? null : story.Objective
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
            }
            finally { if (File.Exists(temp)) File.Delete(temp); }
        }
    }
}

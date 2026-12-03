using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Media.Imaging;
using JsonObject = System.Collections.Generic.Dictionary<string, object>;

namespace StarbondMap
{
    internal enum WikiFeature { None, ChipoPuzzle, ExplorationChallenge, Umi, Astraxiom, StarNode, SimpleNode, TeleportPortal, Reading, FixedChest }

    internal sealed class WikiPoint
    {
        private static readonly string[] NoChipos = new string[0];
        internal readonly string Id, Name, Type, TeleportLandingId, ChipoStoryCondition;
        internal readonly string[] Keys, ChipoIds;
        internal readonly int AreaId;
        private readonly string[] conditionalChipos;
        internal readonly PointF Location;
        internal readonly WikiFeature Feature, Icon;
        private readonly bool regionCounted;
        internal WikiPoint(string id, string name, string type, string[] keys, PointF location, string categoryLabel = null,
            string teleportLandingId = null, string[] chipoIds = null, string[] conditionalChipos = null,
            WikiFeature mapIcon = WikiFeature.None, string chipoStoryCondition = null)
            : this(id, name, type, keys, location, FeatureFromPoint(type, categoryLabel), false,
                teleportLandingId, chipoIds, conditionalChipos, mapIcon: mapIcon, chipoStoryCondition: chipoStoryCondition) { }

        internal WikiPoint(string id, string name, string type, string[] keys, PointF location, WikiFeature feature, bool regionCounted,
            string teleportLandingId = null, string[] chipoIds = null, string[] conditionalChipos = null, int areaId = 0,
            WikiFeature mapIcon = WikiFeature.None, string chipoStoryCondition = null)
        {
            Id = id; Name = name; Type = type; Keys = keys; Location = location;
            Feature = feature; TeleportLandingId = teleportLandingId;
            ChipoIds = chipoIds ?? NoChipos;
            ChipoStoryCondition = chipoStoryCondition;
            this.conditionalChipos = conditionalChipos ?? NoChipos;
            Icon = mapIcon != WikiFeature.None ? mapIcon : feature != WikiFeature.None ? feature : AnchorIcon();
            this.regionCounted = regionCounted;
            AreaId = areaId;
        }

        private WikiFeature AnchorIcon()
        {
            if (!IsAnchor || IsTeleportLanding) return WikiFeature.None;
            if (Type == "star_node") return WikiFeature.StarNode;
            return Name.EndsWith("简易节点", StringComparison.Ordinal) ? WikiFeature.SimpleNode : WikiFeature.TeleportPortal;
        }

        private static WikiFeature FeatureFromPoint(string type, string label)
        {
            switch (type)
            {
                case "puzzle":
                case "puzzle_thunder":
                case "puzzle_wind":
                case "puzzle_water": return WikiFeature.ChipoPuzzle;
                case "challenge": return label == "挑战" || label == "探索挑战" ? WikiFeature.ExplorationChallenge : WikiFeature.None;
                case "umi": return WikiFeature.Umi;
                case "astraxiom": return WikiFeature.Astraxiom;
                default: return WikiFeature.None;
            }
        }
        internal bool IsAnchor { get { return Type == "teleport" || Type == "star_node"; } }
        internal bool IsReferencePoint { get { return Icon == WikiFeature.Reading || Icon == WikiFeature.FixedChest; } }
        internal WikiFeature EncounterKind { get { return IsReferencePoint ? Icon : Feature; } }
        internal bool ConditionalSpawnFor(string id) { return System.Array.IndexOf(conditionalChipos, id) >= 0; }
        internal bool IsTeleportLanding { get { return Id.StartsWith(TeleportAnchor.LandingPrefix, StringComparison.Ordinal); } }
        internal bool HasAnchorName { get { return Name != Id && Name != "传送点" && !Name.StartsWith("落点 ", StringComparison.Ordinal); } }
        internal string FeatureLabel
        {
            get
            {
                switch (EncounterKind)
                {
                    case WikiFeature.ChipoPuzzle: return "奇波解谜";
                    case WikiFeature.ExplorationChallenge: return "探索挑战";
                    case WikiFeature.Umi: return "乌咪";
                    case WikiFeature.Astraxiom: return "星律";
                    case WikiFeature.Reading: return "书籍";
                    case WikiFeature.FixedChest: return "宝箱";
                    default: return null;
                }
            }
        }

        public override string ToString()
        {
            string category = IsReferencePoint ? (Icon == WikiFeature.Reading ? "阅读物" : "固定宝箱") : FeatureLabel;
            string title = category == null || category == Name ? Name : category + " · " + Name;
            if (Feature != WikiFeature.None && !regionCounted) title += "（基础点位）";
            return string.Format("{0}  ({1:0}, {2:0})", title, Location.X, Location.Y);
        }
    }

    internal sealed class TeleportAnchor
    {
        internal const string LandingPrefix = "world_borthpos.json:";
        internal readonly WikiPoint Point;
        internal readonly PointF Landing;

        private TeleportAnchor(WikiPoint point, PointF landing)
        {
            Point = point;
            Landing = landing;
        }

        internal static TeleportAnchor[] Build(WikiPoint[] points)
        {
            WikiPoint[] arrivals = points.Where(point => point.IsTeleportLanding).ToArray();
            WikiPoint[] facilities = points.Where(point => point.IsAnchor && !point.IsTeleportLanding).ToArray();
            var links = facilities.Where(point => point.TeleportLandingId != null).ToLookup(point => point.TeleportLandingId, StringComparer.Ordinal);
            var arrivalIds = new HashSet<string>(arrivals.Select(point => point.Id), StringComparer.Ordinal);
            var anchors = new List<TeleportAnchor>();
            foreach (WikiPoint landing in arrivals)
            {
                WikiPoint[] sources = links[landing.Id].Where(point => point.HasAnchorName).ToArray();
                WikiPoint label = sources.Length > 0 && sources.All(point => point.Name == sources[0].Name) ? sources[0] :
                    sources.Length == 0 && landing.HasAnchorName ? landing : null;
                anchors.Add(new TeleportAnchor(label, landing.Location));
            }
            foreach (WikiPoint facility in facilities.Where(point => !arrivalIds.Contains(point.TeleportLandingId) && point.HasAnchorName))
                anchors.Add(new TeleportAnchor(facility, facility.Location));
            return anchors.ToArray();
        }

        internal static TeleportAnchor FindNear(TeleportAnchor[] candidates, PointF position, double miniScale)
        {
            TeleportAnchor nearest = null;
            double first = double.PositiveInfinity, second = double.PositiveInfinity;
            foreach (TeleportAnchor candidate in candidates)
            {
                double distance = Similarity.Distance(candidate.Landing, position);
                if (distance < first)
                {
                    second = first;
                    first = distance;
                    nearest = candidate;
                }
                else if (distance < second) second = distance;
            }
            return nearest != null && nearest.Point != null && first <= miniScale * 29 && second - first >= miniScale * 6 ? nearest : null;
        }
    }

    internal sealed class ExplorationArea
    {
        internal readonly int Id;
        internal readonly string Name;
        internal readonly PointF[] Outline;

        internal ExplorationArea(int id, string name, PointF[] outline) { Id = id; Name = name; Outline = outline; }

        internal bool Contains(PointF point)
        {
            bool inside = false;
            for (int i = 0, j = Outline.Length - 1; i < Outline.Length; j = i++)
            {
                PointF a = Outline[i], b = Outline[j];
                if ((a.Y > point.Y) != (b.Y > point.Y) && point.X < a.X + (b.X - a.X) * (point.Y - a.Y) / (b.Y - a.Y))
                    inside = !inside;
            }
            return inside;
        }

        internal static ExplorationArea AtPosition(IEnumerable<ExplorationArea> areas, PointF point, ExplorationArea previous)
        {
            if (previous != null && previous.Contains(point)) return previous;
            ExplorationArea[] matches = areas.Where(area => area.Contains(point)).Take(2).ToArray();
            return matches.Length == 1 ? matches[0] : null;
        }

        public override string ToString() { return Name; }
    }

    internal sealed class MapPointSet
    {
        internal static readonly ExplorationArea[] NoAreas = new ExplorationArea[0];
        internal readonly WikiPoint[] Points;
        internal readonly ExplorationArea[] Areas;

        internal MapPointSet(WikiPoint[] points, ExplorationArea[] areas = null) { Points = points; Areas = areas ?? NoAreas; }
    }

    internal sealed class MapDefinition
    {
        internal readonly string Id, Name, DataPath, ImagePath, TileUrl;
        internal readonly Size Size;
        internal readonly int MinZoom, MaxZoom;

        internal MapDefinition(string id, string name, Size size, string dataPath, string imagePath, string tileUrl, int minZoom, int maxZoom)
        {
            Id = id; Name = name; Size = size; DataPath = dataPath; ImagePath = imagePath;
            TileUrl = tileUrl; MinZoom = minZoom; MaxZoom = maxZoom;
        }

        internal static double UnitsPerTile(int zoom) { return 256 * Math.Pow(2, 7 - zoom); }
        internal int TileX(double x, int zoom) { return (int)Math.Floor((x - Size.Width / 2.0) / UnitsPerTile(zoom)); }
        internal int TileY(double y, int zoom) { return (int)Math.Floor((y - Size.Height / 2.0) / UnitsPerTile(zoom)); }
        public override string ToString() { return Name; }
    }

    internal struct Tile : IEquatable<Tile>
    {
        internal readonly int Zoom, X, Y;
        internal Tile(int zoom, int x, int y) { Zoom = zoom; X = x; Y = y; }
        public bool Equals(Tile other) { return Zoom == other.Zoom && X == other.X && Y == other.Y; }
        public override bool Equals(object obj) { return obj is Tile && Equals((Tile)obj); }
        public override int GetHashCode() { unchecked { return (Zoom * 397 ^ X) * 397 ^ Y; } }
    }

    internal sealed class MapRaster : IDisposable
    {
        internal readonly Bitmap Image;
        internal readonly GrayRaster Reference;
        internal readonly int MissingTiles;
        internal MapRaster(Bitmap image, GrayRaster reference, int missing)
        {
            Image = image; Reference = reference; MissingTiles = missing;
        }
        public void Dispose() { Image.Dispose(); }
    }

    internal static class WikiClient
    {
        internal const string Version = "3217420";
        private const string TileHost = "wiki-dev-patch-oss.oss-cn-hangzhou.aliyuncs.com";
        private static readonly Uri BaseUri = new Uri("https://promilia.wiki/interactive-map/");
        internal static string CacheFolder = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "地图数据", Version);
        internal static bool AllowDownloads = true;
        private static readonly object CacheWriteGate = new object();
        private static readonly Regex Wrapper = new Regex(@"^\s*window\.TCMapData\.receive\(""(?<id>tc-\d+)""\s*,\s*""(?<data>[A-Za-z0-9+/=]+)""\s*\);\s*$",
            RegexOptions.CultureInvariant, TimeSpan.FromSeconds(3));
        internal static readonly string[] MapIds = { "tc-200000", "tc-100000", "tc-101000" };
        // 素素地图固定宝箱与公测 Wiki 缓存按场景、游戏点位 ID 和投影坐标交叉核对。
        // 新芽山谷有八个已核对的金质宝箱在 Wiki 中归为采集物。
        private static readonly HashSet<string> FixedChestIds = new HashSet<string>(StringComparer.Ordinal)
        {
            "worldmap_100.json:1301040", "worldmap_100.json:1301041", "worldmap_100.json:1301042",
            "worldmap_100.json:1301043", "worldmap_100.json:2610493", "worldmap_100.json:2610497",
            "worldmap_100.json:2610648", "worldmap_100.json:2610649", "worldmap_100.json:2610650",
            "worldmap_100.json:2610651", "worldmap_100.json:2610652", "worldmap_100.json:2610653",
            "worldmap_100.json:2610654", "worldmap_100.json:2610655", "worldmap_100.json:2610656",
            "worldmap_100.json:2610657", "worldmap_100.json:3600002", "worldmap_100.json:3600012",
            "worldmap_100.json:3600015", "worldmap_100.json:3600042", "worldmap_100.json:3600046",
            "worldmap_100.json:3600047", "worldmap_100.json:3600049", "worldmap_100.json:3600072",
            "worldmap_100.json:3600103", "worldmap_100.json:3600104", "worldmap_100.json:3600105",
            "worldmap_100.json:3600106", "worldmap_100.json:3600107", "worldmap_100.json:3600108",
            "worldmap_100.json:3600109", "worldmap_100.json:3600110", "worldmap_100.json:3600111",
            "worldmap_100.json:3600120", "worldmap_100.json:3600756", "worldmap_100.json:3600758",
            "worldmap_100.json:3600759", "worldmap_100.json:3600760", "worldmap_100.json:3600770",
            "worldmap_100.json:3600771", "worldmap_100.json:3600773", "worldmap_100.json:3600776",
            "worldmap_100.json:4000002", "worldmap_100.json:4000003", "worldmap_100.json:4000004",
            "worldmap_100.json:4000005", "worldmap_100.json:4000006", "worldmap_100.json:400358",
            "worldmap_100.json:400359", "worldmap_100.json:400360", "worldmap_100.json:401151",
            "worldmap_100.json:401152", "worldmap_100.json:401153", "worldmap_100.json:401154",
            "worldmap_100.json:401155", "worldmap_100.json:401156", "worldmap_100.json:401157",
            "worldmap_100.json:5400013",
            "worldmap_100.json:2610107", "worldmap_100.json:3600051", "worldmap_100.json:3600057",
            "worldmap_100.json:3600064", "worldmap_100.json:3600080", "worldmap_100.json:4000018",
            "worldmap_100.json:4000019", "worldmap_100.json:5400014",
            "worldmap_101.json:2500145", "worldmap_101.json:2500147", "worldmap_101.json:2500148",
            "worldmap_101.json:2500153", "worldmap_101.json:400813", "worldmap_101.json:400814",
            "worldmap_101.json:400815", "worldmap_101.json:5900284", "worldmap_101.json:5900785",
            "worldmap_200.json:400172", "worldmap_200.json:400173", "worldmap_200.json:400174",
            "worldmap_200.json:400175", "worldmap_200.json:400176", "worldmap_200.json:400177",
            "worldmap_200.json:400178", "worldmap_200.json:400179",
        };

        internal static MapDefinition[] LoadCatalog(CancellationToken stop)
        {
            return ReadAsset(new Uri(BaseUri, "map-config.json"), 65536, stop, ParseCatalog);
        }

        internal static ChipoSpecies[] LoadChipoCatalog(CancellationToken stop)
        {
            using (var file = File.OpenRead(Path.Combine(CacheFolder, "chipo-catalog.json")))
                return ChipoSpecies.ParseCatalog(JsonFields.Parse(ReadLimited(file, 512 * 1024, stop)));
        }

        internal static Dictionary<int, HashSet<string>> LoadChipoAreaRoster(ChipoSpecies[] catalog, CancellationToken stop)
        {
            string path = Path.Combine(CacheFolder, "chipo-area-roster.json");
            var result = new Dictionary<int, HashSet<string>>();
            if (!File.Exists(path)) return result;

            try
            {
                JsonObject root;
                using (var file = File.OpenRead(path))
                    root = JsonFields.Parse(ReadLimited(file, 64 * 1024, stop));
                RequireVersion(JsonFields.String(root, "sourcePackageVersion"), Version);
                if (JsonFields.String(root, "schemaVersion") != "starbond-chipo-area-roster/1")
                    throw new InvalidDataException("奇波子区名单格式不符。");
                var known = new HashSet<string>(catalog.Where(species => species.RewardGoal > 0).Select(species => species.Id),
                    StringComparer.Ordinal);
                foreach (object item in JsonFields.Array(root, "areas"))
                {
                    stop.ThrowIfCancellationRequested();
                    JsonObject area = JsonFields.AsObject(item, "奇波子区");
                    int id = JsonFields.Integer(area, "id");
                    var species = new HashSet<string>(StringComparer.Ordinal);
                    foreach (object value in JsonFields.Array(area, "species"))
                    {
                        string speciesId = value as string;
                        if (!known.Contains(speciesId) || !species.Add(speciesId))
                            throw new InvalidDataException("奇波子区名单包含未知或重复的图鉴 ID。");
                    }
                    if (id <= 0 || species.Count == 0 || result.ContainsKey(id))
                        throw new InvalidDataException("奇波子区名单包含无效或重复的区域。");
                    result.Add(id, species);
                }
                return result;
            }
            catch (Exception error)
            {
                if (!(error is IOException || error is InvalidDataException || error is UnauthorizedAccessException ||
                    error is ArgumentException || error is InvalidOperationException)) throw;
                System.Diagnostics.Trace.TraceWarning("无法读取奇波子区名单，使用 Wiki 刷新点参考。{0}", error.Message);
                return new Dictionary<int, HashSet<string>>();
            }
        }

        private static MapDefinition[] ParseCatalog(byte[] bytes)
        {
            JsonObject root = JsonFields.Parse(bytes);
            RequireVersion(JsonFields.String(root, "sourcePackageVersion"), Version);
            JsonObject maps = JsonFields.Object(root, "maps");
            var catalog = new List<MapDefinition>();
            foreach (string id in MapIds)
            {
                JsonObject map = JsonFields.Object(maps, id);
                RequireVersion(JsonFields.String(map, "sourcePackageVersion"), Version);
                JsonObject points = JsonFields.Object(map, "officialData");
                string dataPath = JsonFields.String(points, "url"), name = JsonFields.String(map, "name");
                if (JsonFields.String(points, "key") != id || dataPath != "data/cn-" + Version + "/" + id + ".js")
                    throw new InvalidDataException("Wiki 点位路径或地图标识与公测版本不一致。");
                int expected = id == "tc-200000" ? 2048 : 8192;
                Size size = new Size(JsonFields.Integer(map, "width"), JsonFields.Integer(map, "height"));
                if (size.Width != expected || size.Height != expected) throw new InvalidDataException("Wiki 地图尺寸与当前版本不一致。");
                if (id == "tc-200000")
                {
                    string image = JsonFields.String(map, "image");
                    if (image != "native/tex_minimap_200000.webp") throw new InvalidDataException("Wiki 村庄底图路径不符。");
                    catalog.Add(new MapDefinition(id, name, size, dataPath, image, null, 0, 0));
                    continue;
                }
                JsonObject provider = JsonFields.Object(map, "bwiki");
                string tileUrl = JsonFields.String(provider, "tileUrl");
                int minZoom = JsonFields.Integer(provider, "minZoom"), maxZoom = JsonFields.Integer(provider, "maxZoom");
                if (minZoom != 4 || maxZoom < minZoom || maxZoom > 9 || JsonFields.Integer(provider, "tileSize") != 256 ||
                    JsonFields.Integer(provider, "zoomOffset") != 7 || !tileUrl.Contains("{x}") || !tileUrl.Contains("{y}") || !tileUrl.Contains("{z}"))
                    throw new InvalidDataException("Wiki 区域瓦片配置与当前坐标系不一致。");
                ValidateUri(ResolveTileUri(tileUrl, new Tile(minZoom, 0, 0)), TileHost);
                catalog.Add(new MapDefinition(id, name, size, dataPath, null, tileUrl, minZoom, maxZoom));
            }
            return catalog.ToArray();
        }

        internal static WikiPoint[] LoadPoints(MapDefinition map, CancellationToken stop)
        {
            return LoadMapPoints(map, stop).Points;
        }

        internal static MapPointSet LoadMapPoints(MapDefinition map, CancellationToken stop)
        {
            Uri url = new Uri(BaseUri, map.DataPath);
            ValidateUri(url, BaseUri.Host);
            WikiPoint[] points = ReadAsset(url, 5 * 1024 * 1024, stop, bytes => ParsePoints(map, bytes, stop));
            if (map.Id == MapIds[0]) return new MapPointSet(points);
            try
            {
                var regionUrl = new Uri(BaseUri, "js/region-exploration-data.js");
                MapPointSet region = ReadAsset(regionUrl, 2 * 1024 * 1024, stop, bytes => ParseRegionPoints(map, bytes, stop));
                var regionIds = new HashSet<string>(region.Points.Select(point => point.Id), StringComparer.Ordinal);
                var allOfficial = points.ToLookup(point => point.Id, StringComparer.Ordinal);
                var merged = new List<WikiPoint>(points.Length);
                foreach (WikiPoint point in points)
                {
                    if (regionIds.Contains(point.Id)) continue;
                    merged.Add(point.Feature == WikiFeature.None ? point :
                        new WikiPoint(point.Id, point.Name, point.Type, point.Keys, point.Location, WikiFeature.None, false, point.TeleportLandingId));
                }
                foreach (WikiPoint point in region.Points)
                {
                    IEnumerable<WikiPoint> originals = allOfficial[point.Id];
                    WikiPoint original = originals.FirstOrDefault();
                    merged.Add(original == null ? point : new WikiPoint(point.Id, point.Name, original.Type,
                        point.Keys.Concat(originals.SelectMany(item => item.Keys)).Distinct(StringComparer.Ordinal).ToArray(),
                        point.Location, point.Feature, true, original.TeleportLandingId, areaId: point.AreaId));
                }
                return new MapPointSet(merged.ToArray(), region.Areas);
            }
            catch (Exception error)
            {
                if (!(error is WebException || error is IOException || error is InvalidDataException || error is UnauthorizedAccessException ||
                    error is ArgumentException || error is FormatException || error is InvalidOperationException || error is NotSupportedException)) throw;
                System.Diagnostics.Trace.TraceWarning("无法加载区域探索点位，显示 Wiki 基础点位。{0}", error.Message);
                return new MapPointSet(points);
            }
        }

        private static MapPointSet ParseRegionPoints(MapDefinition map, byte[] bytes, CancellationToken stop)
        {
            const string prefix = "window.RegionExplorationData=";
            string wrapped = new UTF8Encoding(false, true).GetString(bytes).Trim().TrimStart('\ufeff');
            if (!wrapped.StartsWith(prefix, StringComparison.Ordinal) || !wrapped.EndsWith(";", StringComparison.Ordinal))
                throw new InvalidDataException("Wiki 区域探索数据包装格式不符。");
            JsonObject root = JsonFields.Parse(Encoding.UTF8.GetBytes(wrapped.Substring(prefix.Length, wrapped.Length - prefix.Length - 1)));
            RequireVersion(JsonFields.String(root, "resourceVersion"), Version);
            var result = new List<WikiPoint>();
            var areas = new List<ExplorationArea>();
            var areaIds = new HashSet<int>();
            var visited = new HashSet<string>(StringComparer.Ordinal);
            var categories = new HashSet<WikiFeature>();
            foreach (object rawArea in JsonFields.Array(JsonFields.Object(root, "maps"), map.Id))
            {
                var area = JsonFields.AsObject(rawArea, "探索区域");
                int areaId = JsonFields.Integer(area, "id");
                PointF[] outline = JsonFields.Array(area, "outline").Select(vertex => ProjectAreaCoordinate(map, vertex as object[])).ToArray();
                if (areaId <= 0 || !areaIds.Add(areaId) || outline.Length < 3) throw new InvalidDataException("Wiki 探索子区边界或标识不符。");
                areas.Add(new ExplorationArea(areaId, JsonFields.String(area, "name"), outline));
                foreach (object rawGoal in JsonFields.Array(area, "goals"))
                {
                    stop.ThrowIfCancellationRequested();
                    var goal = JsonFields.AsObject(rawGoal, "探索目标");
                    string category = JsonFields.String(goal, "category");
                    WikiFeature feature;
                    switch (category)
                    {
                        case "puzzle": feature = WikiFeature.ChipoPuzzle; break;
                        case "challenge": feature = WikiFeature.ExplorationChallenge; break;
                        case "wumi": feature = WikiFeature.Umi; break;
                        case "astral": feature = WikiFeature.Astraxiom; break;
                        default: continue;
                    }
                    string goalKey = JsonFields.String(goal, "key");
                    foreach (object rawPin in JsonFields.Array(goal, "points"))
                    {
                        var pin = JsonFields.AsObject(rawPin, "探索点位");
                        string id = JsonFields.String(pin, "id"), name = JsonFields.String(pin, "name");
                        object[] coordinate = JsonFields.Array(pin, "map");
                        if (!visited.Add(id)) throw new InvalidDataException("Wiki 区域探索点位标识重复。");
                        PointF location = ProjectAreaCoordinate(map, coordinate);
                        if (!Calibration.InsideMap(location, map.Size)) throw new InvalidDataException("Wiki 区域探索点位超出地图范围。");
                        var keys = new HashSet<string>(StringComparer.Ordinal) { id, goalKey };
                        if (pin.ContainsKey("completionKeys"))
                            foreach (object alias in JsonFields.Array(pin, "completionKeys"))
                            {
                                string key = alias as string;
                                if (string.IsNullOrWhiteSpace(key)) throw new InvalidDataException("Wiki 区域探索完成键无效。");
                                keys.Add(key);
                            }
                        result.Add(new WikiPoint(id, name, category, keys.ToArray(), location, feature, true, areaId: areaId));
                        categories.Add(feature);
                    }
                }
            }
            if (categories.Count != 4) throw new InvalidDataException("Wiki 区域探索数据缺少类别。");
            return new MapPointSet(result.ToArray(), areas.ToArray());
        }

        private static PointF ProjectAreaCoordinate(MapDefinition map, object[] coordinate)
        {
            if (coordinate == null || coordinate.Length != 2) throw new InvalidDataException("Wiki 探索坐标格式不符。");
            var point = new PointF((float)JsonFields.Number(coordinate[1], "lng"), map.Size.Height - (float)JsonFields.Number(coordinate[0], "lat"));
            if (float.IsInfinity(point.X) || float.IsInfinity(point.Y)) throw new InvalidDataException("Wiki 探索坐标超出数值范围。");
            return point;
        }

        private static WikiPoint[] ParsePoints(MapDefinition map, byte[] data, CancellationToken stop)
        {
            Match match = Wrapper.Match(Encoding.UTF8.GetString(data).TrimStart('\ufeff'));
            if (!match.Success || match.Groups["id"].Value != map.Id)
                throw new InvalidDataException("Wiki 点位包格式或地图标识不符。");
            JsonObject root;
            using (var encoded = new MemoryStream(Convert.FromBase64String(match.Groups["data"].Value)))
            using (var zip = new GZipStream(encoded, CompressionMode.Decompress))
                root = JsonFields.Parse(ReadLimited(zip, 34 * 1024 * 1024, stop));
            if (JsonFields.String(root, "mapId") != map.Id) throw new InvalidDataException("Wiki 点位包地图标识不一致。");
            RequireVersion(JsonFields.String(root, "sourceVersion"), "CN-PC-" + Version);
            var result = new List<WikiPoint>();
            var entries = JsonFields.Array(root, "points").Select(entry => JsonFields.AsObject(entry, "Wiki 点位")).ToArray();
            var poolControls = new HashSet<string>(entries.Select(point => JsonFields.OptionalObject(point, "randomPool"))
                .Where(pool => pool != null).Select(pool => JsonFields.OptionalString(pool, "controlPointId"))
                .Where(id => id != null), StringComparer.Ordinal);
            foreach (JsonObject point in entries)
            {
                stop.ThrowIfCancellationRequested();
                JsonObject position = JsonFields.Object(point, "map");
                string id = JsonFields.String(point, "id"), name = JsonFields.OptionalString(point, "displayName") ?? id;
                var at = new PointF((float)JsonFields.Number(position, "lng"), map.Size.Height - (float)JsonFields.Number(position, "lat"));
                if (!Calibration.InsideMap(at, map.Size)) continue;
                var keys = new HashSet<string>(StringComparer.Ordinal) { id };
                foreach (string field in new[] { "canonicalId", "progressKey" })
                {
                    string alias = JsonFields.OptionalString(point, field);
                    if (!string.IsNullOrEmpty(alias)) keys.Add(alias);
                }
                object aliases;
                if (point.TryGetValue("progressAliases", out aliases) && aliases is object[])
                    foreach (string alias in ((object[])aliases).OfType<string>()) keys.Add(alias);
                string type = JsonFields.OptionalString(point, "markerType");
                JsonObject raw = JsonFields.OptionalObject(point, "raw");
                object story;
                bool isStory = raw != null && raw.TryGetValue("isstory", out story) && object.Equals(story, 1);
                var capture = poolControls.Contains(id) || isStory ? null : JsonFields.OptionalObject(point, "capture");
                string[] chipos = null;
                string[] conditional = null;
                string appearance = null;
                if (capture != null)
                {
                    var species = JsonFields.OptionalArray(capture, "entries").OfType<JsonObject>().ToArray();
                    chipos = species.Select(item => JsonFields.OptionalString(item, "petId"))
                        .Where(ChipoSpecies.IsId).Distinct(StringComparer.Ordinal).ToArray();
                    appearance = raw == null ? null : JsonFields.OptionalString(raw, "appearCond");
                    bool restricted = point.ContainsKey("randomPool") || !string.IsNullOrEmpty(appearance);
                    conditional = restricted ? chipos : chipos.Where(pet => !species.Where(item => JsonFields.OptionalString(item, "petId") == pet)
                        .SelectMany(item => JsonFields.OptionalArray(item, "branches").OfType<JsonObject>()).Any(IsUnrestrictedSpawn)).ToArray();
                }
                string label = JsonFields.OptionalString(point, "categoryLabel");
                WikiFeature mapIcon = WikiFeature.None;
                if (type == "book" && label == "阅读物") mapIcon = WikiFeature.Reading;
                if (FixedChestIds.Contains(id) && ((type == "chest" && label == "宝箱") ||
                    (type == "flower" && label == "采集物" && name == "金质宝箱"))) mapIcon = WikiFeature.FixedChest;
                result.Add(new WikiPoint(id, name, type, keys.ToArray(), at, label,
                    type == "star_node" || type == "teleport" ? LinkedLandingId(point) : null, chipos, conditional, mapIcon,
                    ChipoSpawnStory.KnownCondition(appearance)));
            }
            if (result.Count == 0) throw new InvalidDataException("Wiki 没有返回有效点位。");
            return result.ToArray();
        }

        private static bool IsUnrestrictedSpawn(JsonObject branch)
        {
            JsonObject probability = JsonFields.OptionalObject(branch, "probability");
            object day, night;
            return JsonFields.OptionalString(branch, "branch") == "default" && probability != null &&
                probability.TryGetValue("day", out day) && probability.TryGetValue("night", out night) &&
                FullChance(day) && FullChance(night);
        }

        private static bool FullChance(object value)
        {
            return (value is int || value is double || value is decimal) && Convert.ToDouble(value) == 100;
        }

        private static string LinkedLandingId(JsonObject point)
        {
            object rawValue, expandId;
            if (!point.TryGetValue("raw", out rawValue)) return null;
            var raw = rawValue as JsonObject;
            if (raw == null || !raw.TryGetValue("expandId", out expandId) || !(expandId is int) || (int)expandId <= 0) return null;
            return TeleportAnchor.LandingPrefix + ((int)expandId).ToString(System.Globalization.CultureInfo.InvariantCulture);
        }

        internal static MapRaster LoadRaster(MapDefinition map, CancellationToken stop)
        {
            if (map.ImagePath != null)
            {
                Uri image = new Uri(BaseUri, map.ImagePath);
                ValidateUri(image, BaseUri.Host);
                Bitmap full = ReadAsset(image, 10 * 1024 * 1024, stop, bytes => DecodeWebp(bytes, map.Size));
                try { return new MapRaster(full, GrayRaster.FromBitmap(full, 1), 0); }
                catch { full.Dispose(); throw; }
            }
            int zoom = map.MinZoom;
            int left = map.TileX(0, zoom), top = map.TileY(0, zoom);
            int across = map.TileX(map.Size.Width - 1, zoom) - left + 1, down = map.TileY(map.Size.Height - 1, zoom) - top + 1;
            var mosaic = new Bitmap(across * 256, down * 256, PixelFormat.Format24bppRgb);
            int missing = 0;
            try
            {
                using (Graphics canvas = Graphics.FromImage(mosaic))
                {
                    canvas.Clear(Color.FromArgb(24, 30, 34));
                    Parallel.For(0, across * down, new ParallelOptions { MaxDegreeOfParallelism = 4, CancellationToken = stop }, i =>
                    {
                        int x = i % across, y = i / across;
                        try
                        {
                            using (Bitmap image = LoadTile(map, new Tile(zoom, left + x, top + y), stop))
                                lock (canvas)
                                    DrawOverviewTile(canvas, image, x, y);
                        }
                        catch (WebException) { Interlocked.Increment(ref missing); }
                        catch (InvalidDataException) { Interlocked.Increment(ref missing); }
                        catch (IOException) { stop.ThrowIfCancellationRequested(); Interlocked.Increment(ref missing); }
                        catch (ArgumentException) { Interlocked.Increment(ref missing); }
                    });
                }
                if (missing == across * down) throw new IOException("Wiki 区域底图瓦片全部读取失败，请重试。");
                return new MapRaster(mosaic, GrayRaster.FromBitmap(mosaic, MapDefinition.UnitsPerTile(zoom) / 256), missing);
            }
            catch { mosaic.Dispose(); throw; }
        }

        internal static void DrawOverviewTile(Graphics canvas, Bitmap image, int column, int row)
        {
            canvas.DrawImage(image, new Rectangle(column * 256, row * 256, 256, 256), 0, 0, 256, 256, GraphicsUnit.Pixel);
        }

        internal static Bitmap LoadTile(MapDefinition map, Tile tile, CancellationToken stop)
        {
            Uri uri = ResolveTileUri(map.TileUrl, tile);
            ValidateUri(uri, TileHost);
            const int tileLimit = 2 * 1024 * 1024;
            if (tile.Zoom == map.MinZoom) return ReadAsset(uri, tileLimit, stop, DecodeTile);
            return DecodeTile(Download(uri, tileLimit, stop));
        }

        internal static Bitmap LoadFeatureIcon(WikiFeature feature, CancellationToken stop)
        {
            const int iconLimit = 128 * 1024;
            string name;
            switch (feature)
            {
                case WikiFeature.ChipoPuzzle: name = "kibo-puzzle"; break;
                case WikiFeature.ExplorationChallenge: name = "challenge"; break;
                case WikiFeature.Umi: name = "wumi"; break;
                case WikiFeature.Astraxiom: name = "astraxiom"; break;
                case WikiFeature.StarNode: name = "teleport-star"; break;
                case WikiFeature.SimpleNode: name = "teleport-simple"; break;
                case WikiFeature.TeleportPortal: name = "teleport-portal"; break;
                default: throw new ArgumentOutOfRangeException("feature");
            }
            if (feature == WikiFeature.StarNode || feature == WikiFeature.SimpleNode)
            {
                string blueIcon = Path.Combine(CacheFolder, name + "-blue.png");
                if (File.Exists(blueIcon))
                {
                    try
                    {
                        using (var stream = new FileStream(blueIcon, FileMode.Open, FileAccess.Read, FileShare.Read))
                            return DecodeFeatureIcon(ReadLimited(stream, iconLimit, stop));
                    }
                    catch (Exception error)
                    {
                        if (!(error is IOException || error is UnauthorizedAccessException || error is InvalidDataException ||
                            error is ArgumentException || error is System.Runtime.InteropServices.ExternalException)) throw;
                        System.Diagnostics.Trace.TraceWarning("蓝色节点图案无法读取，使用 Wiki 图案。{0}", error.Message);
                    }
                }
            }
            var url = new Uri(BaseUri, "assets/game-map-icons/pins/" + name + ".png");
            ValidateUri(url, BaseUri.Host);
            return ReadAsset(url, iconLimit, stop, DecodeFeatureIcon);
        }

        private static Bitmap DecodeFeatureIcon(byte[] bytes)
        {
            var signature = new byte[] { 137, 80, 78, 71, 13, 10, 26, 10 };
            if (bytes.Length < 33 || !bytes.Take(signature.Length).SequenceEqual(signature) ||
                bytes[12] != 'I' || bytes[13] != 'H' || bytes[14] != 'D' || bytes[15] != 'R')
                throw new InvalidDataException("Wiki 专属图标格式不符。");
            int width = bytes[16] << 24 | bytes[17] << 16 | bytes[18] << 8 | bytes[19];
            int height = bytes[20] << 24 | bytes[21] << 16 | bytes[22] << 8 | bytes[23];
            if (width < 8 || width > 128 || height < 8 || height > 128) throw new InvalidDataException("Wiki 专属图标尺寸不符。");
            using (var stream = new MemoryStream(bytes))
            using (Image image = Image.FromStream(stream, true, true))
            {
                if (image.RawFormat.Guid != ImageFormat.Png.Guid || image.Width != width || image.Height != height)
                    throw new InvalidDataException("Wiki 专属图标内容不符。");
                return new Bitmap(image);
            }
        }

        private static Bitmap DecodeTile(byte[] bytes)
        {
            using (var stream = new MemoryStream(bytes))
            using (Image image = Image.FromStream(stream, true, true))
            {
                if (image.Width != 256 || image.Height != 256) throw new InvalidDataException("Wiki 瓦片尺寸不符。");
                return new Bitmap(image);
            }
        }

        internal static Bitmap DecodeWebp(byte[] bytes, Size require)
        {
            try
            {
                using (var input = new MemoryStream(bytes))
                {
                    BitmapFrame frame = BitmapDecoder.Create(input, BitmapCreateOptions.PreservePixelFormat, BitmapCacheOption.OnLoad).Frames[0];
                    if (frame.PixelWidth != require.Width || frame.PixelHeight != require.Height)
                        throw new InvalidDataException("Wiki 村庄底图尺寸不符。");
                    var rgb = new FormatConvertedBitmap(frame, System.Windows.Media.PixelFormats.Bgr24, null, 0);
                    var output = new Bitmap(require.Width, require.Height, PixelFormat.Format24bppRgb);
                    try
                    {
                        BitmapData target = output.LockBits(new Rectangle(Point.Empty, require), ImageLockMode.WriteOnly, PixelFormat.Format24bppRgb);
                        try { rgb.CopyPixels(System.Windows.Int32Rect.Empty, target.Scan0, target.Stride * require.Height, target.Stride); }
                        finally { output.UnlockBits(target); }
                        return output;
                    }
                    catch { output.Dispose(); throw; }
                }
            }
            catch (NotSupportedException ex) { throw new InvalidDataException("Windows 图像组件未能解码 Wiki 的 WebP 底图。", ex); }
        }

        private static Uri ResolveTileUri(string template, Tile tile)
        {
            var invariant = System.Globalization.CultureInfo.InvariantCulture;
            return new Uri(template.Replace("{x}", tile.X.ToString(invariant)).Replace("{y}", tile.Y.ToString(invariant)).Replace("{z}", tile.Zoom.ToString(invariant)));
        }

        private static void ValidateUri(Uri uri, string host)
        {
            if (uri.Scheme != Uri.UriSchemeHttps || uri.Host != host || uri.UserInfo.Length > 0 || !uri.IsDefaultPort)
                throw new InvalidDataException("Wiki 返回了无法验证的资源地址。");
        }

        private static void RequireVersion(string value, string expected)
        {
            if (value != expected) throw new InvalidDataException("Wiki 数据版本不符，需要公测 " + Version + "。");
        }

        private static T ReadAsset<T>(Uri url, int maxBytes, CancellationToken stop, Func<byte[], T> parse) where T : class
        {
            stop.ThrowIfCancellationRequested();
            string key;
            using (var hash = SHA256.Create())
                key = BitConverter.ToString(hash.ComputeHash(Encoding.UTF8.GetBytes(url.AbsoluteUri))).Replace("-", "");
            string path = Path.Combine(CacheFolder, key + ".bin");
            if (File.Exists(path))
            {
                try
                {
                    using (var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read | FileShare.Delete))
                        return parse(ReadLimited(file, maxBytes, stop));
                }
                catch (Exception error)
                {
                    // 格式错误的旧缓存由验证成功的下载替换。
                    if (!(error is IOException || error is UnauthorizedAccessException || error is InvalidDataException ||
                        error is ArgumentException || error is FormatException || error is NotSupportedException ||
                        error is InvalidOperationException || error is RegexMatchTimeoutException)) throw;
                }
            }
            byte[] bytes = Download(url, maxBytes, stop);
            T loaded = parse(bytes);
            if (stop.IsCancellationRequested) return loaded;
            try
            {
                lock (CacheWriteGate)
                {
                    Directory.CreateDirectory(CacheFolder);
                    string temporary = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
                    try
                    {
                        File.WriteAllBytes(temporary, bytes);
                        if (File.Exists(path)) File.Replace(temporary, path, null); else File.Move(temporary, path);
                    }
                    finally { if (File.Exists(temporary)) File.Delete(temporary); }
                }
            }
            catch (IOException error)
            {
                System.Diagnostics.Trace.TraceWarning("无法写入本机 Wiki 地图缓存。{0}", error.Message);
            }
            catch (UnauthorizedAccessException error)
            {
                System.Diagnostics.Trace.TraceWarning("无法写入本机 Wiki 地图缓存。{0}", error.Message);
            }
            return loaded;
        }

        internal sealed class TransientDownloadException : WebException
        {
            internal TransientDownloadException(WebException cause)
                : base("无法读取 Wiki 资源：" + cause.Message, cause) { }
        }

        internal static bool IsTransientDownloadFailure(WebExceptionStatus status, int? httpStatus)
        {
            if (httpStatus.HasValue)
                return httpStatus == 408 || httpStatus == 429 || (httpStatus >= 500 && httpStatus <= 599);
            switch (status)
            {
                case WebExceptionStatus.Timeout:
                case WebExceptionStatus.RequestCanceled: // 本地截止时间也会中止请求，调用方的取消已提前处理。
                case WebExceptionStatus.NameResolutionFailure:
                case WebExceptionStatus.ProxyNameResolutionFailure:
                case WebExceptionStatus.ConnectFailure:
                case WebExceptionStatus.SendFailure:
                case WebExceptionStatus.ReceiveFailure:
                case WebExceptionStatus.ConnectionClosed:
                case WebExceptionStatus.KeepAliveFailure:
                case WebExceptionStatus.PipelineFailure:
                    return true;
                default:
                    return false;
            }
        }

        private static byte[] Download(Uri url, int maxBytes, CancellationToken stop)
        {
            if (!AllowDownloads) throw new IOException("自测需要包内提供完整的地图文件。");
            for (int attempt = 0; ; attempt++)
            {
                stop.ThrowIfCancellationRequested();
                var req = (HttpWebRequest)WebRequest.Create(url);
                req.AllowAutoRedirect = false;
                req.KeepAlive = false;
                // 当前 Wiki 的大图经系统代理可能在响应体中途超时，失败时再走系统配置。
                if (attempt == 0) req.Proxy = null;
                req.Timeout = 6500;
                req.ReadWriteTimeout = 6500;
                req.AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate;
                req.UserAgent = "StarbondMap/1.0";
                req.ServicePoint.ConnectionLimit = 6;
                using (var deadline = CancellationTokenSource.CreateLinkedTokenSource(stop))
                {
                    deadline.CancelAfter(16000);
                    using (deadline.Token.Register(() => req.Abort()))
                    try
                    {
                        using (var response = (HttpWebResponse)req.GetResponse())
                        using (Stream stream = response.GetResponseStream())
                        {
                            if (response.StatusCode != HttpStatusCode.OK || response.ContentLength > maxBytes)
                                throw new InvalidDataException("Wiki 资源响应无效或超过大小限制。");
                            return ReadLimited(stream, maxBytes, stop);
                        }
                    }
                    catch (WebException ex)
                    {
                        stop.ThrowIfCancellationRequested();
                        using (var response = ex.Response as HttpWebResponse)
                        {
                            if (attempt > 0 || (response != null && (int)response.StatusCode < 500))
                            {
                                int? status = response == null ? (int?)null : (int)response.StatusCode;
                                if (IsTransientDownloadFailure(ex.Status, status))
                                    throw new TransientDownloadException(ex);
                                throw new WebException("无法读取 Wiki 资源：" + ex.Message, ex);
                            }
                        }
                    }
                }
            }
        }

        internal static byte[] ReadLimited(Stream stream, int maxBytes, CancellationToken stop)
        {
            var buffer = new byte[32768];
            using (var output = new MemoryStream())
            {
                int count;
                while ((count = stream.Read(buffer, 0, buffer.Length)) > 0)
                {
                    stop.ThrowIfCancellationRequested();
                    if (output.Length + count > maxBytes) throw new InvalidDataException("数据超过大小限制。");
                    output.Write(buffer, 0, count);
                }
                return output.ToArray();
            }
        }
    }

    internal static class JsonFields
    {
        internal static JavaScriptSerializer Serializer() { return new JavaScriptSerializer { MaxJsonLength = 34 * 1024 * 1024, RecursionLimit = 64 }; }
        internal static JsonObject Parse(byte[] utf8)
        {
            return AsObject(Serializer().DeserializeObject(new UTF8Encoding(false, true).GetString(utf8).TrimStart('\ufeff')), "JSON");
        }
        internal static JsonObject AsObject(object value, string name)
        {
            JsonObject result = value as JsonObject;
            if (result == null) throw new InvalidDataException(name + " 格式不符。");
            return result;
        }
        internal static JsonObject Object(JsonObject source, string key)
        {
            object value;
            source.TryGetValue(key, out value);
            return AsObject(value, key);
        }
        internal static JsonObject OptionalObject(JsonObject source, string key)
        {
            object value;
            return source.TryGetValue(key, out value) ? value as JsonObject : null;
        }
        internal static object[] Array(JsonObject source, string key)
        {
            object value;
            if (source.TryGetValue(key, out value) && value is object[]) return (object[])value;
            throw new InvalidDataException(key + " 应为数组。");
        }
        private static readonly object[] NoItems = new object[0];
        internal static object[] OptionalArray(JsonObject source, string key)
        {
            object value;
            return source.TryGetValue(key, out value) ? value as object[] ?? NoItems : NoItems;
        }
        internal static string OptionalString(JsonObject source, string key)
        {
            object value;
            return source.TryGetValue(key, out value) ? value as string : null;
        }
        internal static string String(JsonObject source, string key)
        {
            string value = OptionalString(source, key);
            if (string.IsNullOrWhiteSpace(value)) throw new InvalidDataException(key + " 缺失或格式不符。");
            return value;
        }
        internal static double Number(JsonObject source, string key)
        {
            object value;
            source.TryGetValue(key, out value);
            return Number(value, key);
        }
        internal static double Number(object value, string key)
        {
            if (value is int || value is long || value is decimal || value is double)
            {
                double number = Convert.ToDouble(value);
                if (!double.IsNaN(number) && !double.IsInfinity(number)) return number;
            }
            throw new InvalidDataException(key + " 应为有限数值。");
        }
        internal static int Integer(JsonObject source, string key)
        {
            double value = Number(source, key);
            if (value != Math.Truncate(value) || value < int.MinValue || value > int.MaxValue) throw new InvalidDataException(key + " 应为整数。");
            return (int)value;
        }
    }

    internal enum EncounterStage { Registered, Pending, Complete }

    internal sealed class Encounter
    {
        internal readonly string MapId, Key, Label, WikiPointKey;
        internal readonly PointF Location;
        internal readonly double Angle, Scale;
        internal readonly byte[] Template;
        internal readonly EncounterStage Stage;
        internal readonly bool IgnoreChallengeCheck;
        internal readonly EncounterStage? StageBeforeManualCompletion;
        internal bool IsManualOnly { get { return Template == null; } }
        internal bool IsManualCompletion { get { return IsManualOnly || StageBeforeManualCompletion.HasValue; } }
        internal Encounter(string map, string key, string label, PointF at, double angle, double scale, byte[] template, EncounterStage stage,
            string wikiPointKey = null, bool ignoreChallengeCheck = false, EncounterStage? stageBeforeManualCompletion = null)
        {
            MapId = map; Key = key; Label = label; Location = at; Angle = angle; Scale = scale; Template = template; Stage = stage;
            WikiPointKey = wikiPointKey;
            IgnoreChallengeCheck = ignoreChallengeCheck;
            StageBeforeManualCompletion = stageBeforeManualCompletion;
        }
        internal Encounter WithStage(EncounterStage stage)
        {
            return new Encounter(MapId, Key, Label, Location, Angle, Scale, Template, stage, WikiPointKey, IgnoreChallengeCheck,
                stage == Stage ? StageBeforeManualCompletion : null);
        }
        internal Encounter WithWikiPoint(string key)
        {
            return new Encounter(MapId, Key, Label, Location, Angle, Scale, Template, Stage, key, IgnoreChallengeCheck, StageBeforeManualCompletion);
        }
        internal Encounter WithObservation(Similarity fit, byte[] template)
        {
            return new Encounter(MapId, Key, Label, Location, fit.Angle, fit.Scale, template, Stage, WikiPointKey,
                IgnoreChallengeCheck, StageBeforeManualCompletion);
        }
        internal Encounter CompleteManually()
        {
            if (Stage == EncounterStage.Complete) return this;
            return new Encounter(MapId, Key, Label, Location, Angle, Scale, Template, EncounterStage.Complete, WikiPointKey,
                IgnoreChallengeCheck, Stage);
        }
        internal Encounter UndoCompletion()
        {
            return new Encounter(MapId, Key, Label, Location, Angle, Scale, Template, StageBeforeManualCompletion ?? EncounterStage.Registered,
                WikiPointKey, IgnoreChallengeCheck || (Stage == EncounterStage.Complete && !StageBeforeManualCompletion.HasValue));
        }
    }

    internal sealed class ProgressStore
    {
        internal const string BackupSchema = "azpr-public-map-progress/1";
        private const string LegacyLocalSchema = "starbond-explore-local/1";
        private const string LocalSchema = "starbond-explore-local/2";
        private const int MaxStore = (8 * 1024 + 64) * 1024;
        private readonly string path;
        private Dictionary<string, HashSet<string>> imported = new Dictionary<string, HashSet<string>>(StringComparer.Ordinal);
        private Dictionary<string, HashSet<string>> minimapHidden = new Dictionary<string, HashSet<string>>(StringComparer.Ordinal);
        private List<Encounter> encounters = new List<Encounter>();
        private bool visibilityDirty;

        internal ProgressStore(string path) { this.path = path; }
        internal IEnumerable<Encounter> Records(string map) { return encounters.Where(e => e.MapId == map); }
        internal HashSet<string> Completed(string map, bool includeManual = true)
        {
            HashSet<string> fromWiki;
            var keys = imported.TryGetValue(map, out fromWiki) ? new HashSet<string>(fromWiki, StringComparer.Ordinal) : new HashSet<string>(StringComparer.Ordinal);
            foreach (Encounter record in Records(map).Where(e => e.Stage == EncounterStage.Complete))
            {
                if (!includeManual && record.IsManualCompletion) continue;
                if (!record.IsManualCompletion || record.WikiPointKey == null) keys.Add(record.Key);
                if (record.WikiPointKey != null) keys.Add(record.WikiPointKey);
            }
            return keys;
        }
        internal bool Imported(string map, string key)
        {
            HashSet<string> keys;
            return imported.TryGetValue(map, out keys) && keys.Contains(key);
        }

        internal bool CanRestoreAutomaticCompletion(Encounter record, string[] pointKeys)
        {
            return record.Stage == EncounterStage.Complete && !record.IsManualCompletion && encounters.Contains(record) &&
                !pointKeys.Any(key => Imported(record.MapId, key)) &&
                !Records(record.MapId).Any(other => other.IsManualCompletion &&
                    pointKeys.Contains(other.WikiPointKey ?? other.Key));
        }

        internal bool RestoreAutomaticCompletion(Encounter record, string[] pointKeys, string currentPointId = null)
        {
            if (!CanRestoreAutomaticCompletion(record, pointKeys)) return false;
            Encounter restored = record.UndoCompletion();
            if (currentPointId != null && currentPointId != (record.WikiPointKey ?? record.Key))
                restored = restored.WithWikiPoint(currentPointId);
            Put(restored, pointKeys);
            return true;
        }

        internal HashSet<string> HiddenOnMinimap(string map)
        {
            CheckMap(map);
            HashSet<string> keys;
            if (!minimapHidden.TryGetValue(map, out keys))
                minimapHidden.Add(map, keys = new HashSet<string>(StringComparer.Ordinal));
            return keys;
        }

        internal bool RememberMinimapVisibility(string map, IEnumerable<string> hide, IEnumerable<string> show)
        {
            HashSet<string> keys = HiddenOnMinimap(map);
            bool changed = false;
            foreach (string key in hide) changed |= keys.Add(key);
            foreach (string key in show) changed |= keys.Remove(key);
            visibilityDirty |= changed;
            return changed;
        }

        internal void SaveMinimapVisibility()
        {
            if (visibilityDirty) Save(imported, encounters);
        }

        internal string Load()
        {
            if (!File.Exists(path)) return null;
            JsonObject root = Read(path, MaxStore);
            RequireIdentity(root, JsonFields.String(root, "schemaVersion") == LocalSchema ? LocalSchema : LegacyLocalSchema);
            Dictionary<string, HashSet<string>> newImported = ReadMaps(root);
            var newRecords = new List<Encounter>();
            var identities = new HashSet<string>(StringComparer.Ordinal);
            foreach (object raw in JsonFields.Array(root, "encounters"))
            {
                JsonObject entry = JsonFields.AsObject(raw, "本机奇遇");
                string map = JsonFields.String(entry, "map"), key = Key(JsonFields.String(entry, "key"));
                CheckMap(map);
                string label = JsonFields.String(entry, "label");
                int stage = JsonFields.Integer(entry, "stage");
                var location = new PointF((float)JsonFields.Number(entry, "x"), (float)JsonFields.Number(entry, "y"));
                byte[] template = Convert.FromBase64String(JsonFields.String(entry, "template"));
                double scale = JsonFields.Number(entry, "scale"), angle = JsonFields.Number(entry, "angle");
                object rawPointKey;
                string pointKey = entry.TryGetValue("wikiPointKey", out rawPointKey) && rawPointKey != null ?
                    JsonFields.String(entry, "wikiPointKey") : null;
                object ignoreCheck;
                if (entry.TryGetValue("ignoreChallengeCheck", out ignoreCheck) && !(ignoreCheck is bool))
                    throw new InvalidDataException("奇遇完成标记忽略项格式不符。");
                object rawPreviousStage;
                EncounterStage? previousStage = entry.TryGetValue("stageBeforeManualCompletion", out rawPreviousStage) && rawPreviousStage != null ?
                    (EncounterStage?)JsonFields.Integer(entry, "stageBeforeManualCompletion") : null;
                var record = new Encounter(map, key, label, location, angle, scale, template, (EncounterStage)stage, pointKey,
                    ignoreCheck is bool && (bool)ignoreCheck, previousStage);
                ValidateRecord(record);
                if (!identities.Add(map + "\n" + key)) throw new InvalidDataException("本机奇遇记录重复。");
                newRecords.Add(record);
            }
            if (root.ContainsKey("manualCompletions"))
            {
                foreach (object raw in JsonFields.Array(root, "manualCompletions"))
                {
                    JsonObject entry = JsonFields.AsObject(raw, "手动完成记录");
                    string map = JsonFields.String(entry, "map"), key = Key(JsonFields.String(entry, "key"));
                    string label = JsonFields.String(entry, "label");
                    var location = new PointF((float)JsonFields.Number(entry, "x"), (float)JsonFields.Number(entry, "y"));
                    var record = new Encounter(map, key, label, location, 0, 1, null, EncounterStage.Complete);
                    ValidateRecord(record);
                    if (!identities.Add(map + "\n" + key)) throw new InvalidDataException("本机奇遇记录重复。");
                    newRecords.Add(record);
                }
            }
            var hidden = new Dictionary<string, HashSet<string>>(StringComparer.Ordinal);
            string warning = null;
            if (root.ContainsKey("minimapHidden"))
            {
                try
                {
                    foreach (var map in JsonFields.Object(root, "minimapHidden"))
                    {
                        try { hidden.Add(map.Key, ReadMapKeys(map.Key, map.Value)); }
                        catch (InvalidDataException error) { warning = "部分隐藏点位读取失败。" + error.Message; }
                    }
                }
                catch (InvalidDataException error) { warning = "隐藏点位记忆读取失败。" + error.Message; }
            }
            imported = newImported;
            minimapHidden = hidden;
            encounters = newRecords;
            visibilityDirty = false;
            return warning;
        }

        internal int Import(string file)
        {
            JsonObject root = Read(file, 1024 * 1024);
            RequireIdentity(root, BackupSchema);
            Dictionary<string, HashSet<string>> incoming = ReadMaps(root);
            Dictionary<string, HashSet<string>> merged = imported.ToDictionary(p => p.Key, p => new HashSet<string>(p.Value, StringComparer.Ordinal), StringComparer.Ordinal);
            int added = 0;
            foreach (var map in incoming)
            {
                HashSet<string> keys;
                if (!merged.TryGetValue(map.Key, out keys)) merged.Add(map.Key, keys = new HashSet<string>(StringComparer.Ordinal));
                foreach (string key in map.Value) if (keys.Add(key)) added++;
            }
            if (added > 0) { Save(merged, encounters); imported = merged; }
            return added;
        }

        internal void Put(Encounter encounter, IEnumerable<string> reveal = null)
        {
            ValidateRecord(encounter);
            var updated = encounters.ToList();
            int at = updated.FindIndex(e => e.MapId == encounter.MapId && e.Key == encounter.Key);
            if (at < 0) updated.Add(encounter); else updated[at] = encounter;
            SaveEncounterChange(updated, encounter.MapId, reveal);
        }

        internal bool RemoveManualCompletion(Encounter encounter, IEnumerable<string> reveal)
        {
            if (!encounter.IsManualOnly || !encounters.Contains(encounter)) return false;
            var updated = encounters.ToList();
            updated.Remove(encounter);
            SaveEncounterChange(updated, encounter.MapId, reveal);
            return true;
        }

        private void SaveEncounterChange(List<Encounter> updated, string map, IEnumerable<string> reveal)
        {
            HashSet<string> hidden = reveal == null ? null : HiddenOnMinimap(map);
            string[] removed = hidden == null ? null : reveal.Where(hidden.Remove).ToArray();
            try { Save(imported, updated); }
            catch
            {
                if (removed != null) hidden.UnionWith(removed);
                throw;
            }
            encounters = updated;
        }

        private static void ValidateRecord(Encounter record)
        {
            CheckMap(record.MapId);
            Key(record.Key);
            if (record.WikiPointKey != null) Key(record.WikiPointKey);
            int size = record.MapId == WikiClient.MapIds[0] ? 2048 : 8192;
            bool validSample = record.IsManualOnly ?
                record.Stage == EncounterStage.Complete && record.WikiPointKey == null && !record.IgnoreChallengeCheck && !record.StageBeforeManualCompletion.HasValue :
                record.Template.Length == IconTemplate.ByteCount;
            bool validManualStage = !record.StageBeforeManualCompletion.HasValue || (record.Stage == EncounterStage.Complete &&
                (record.StageBeforeManualCompletion == EncounterStage.Registered || record.StageBeforeManualCompletion == EncounterStage.Pending));
            if (string.IsNullOrWhiteSpace(record.Label) || record.Label.Length > 320 ||
                record.Stage < EncounterStage.Registered || record.Stage > EncounterStage.Complete ||
                !validSample || !validManualStage ||
                !(record.Scale >= .25 && record.Scale <= 18) || double.IsNaN(record.Angle) || double.IsInfinity(record.Angle) ||
                !Calibration.InsideMap(record.Location, new Size(size, size)))
                throw new InvalidDataException("本机奇遇记录无效。");
        }

        private static Dictionary<string, HashSet<string>> ReadMaps(JsonObject root)
        {
            var result = new Dictionary<string, HashSet<string>>(StringComparer.Ordinal);
            foreach (var map in JsonFields.Object(root, "maps")) result.Add(map.Key, ReadMapKeys(map.Key, map.Value));
            return result;
        }

        private static HashSet<string> ReadMapKeys(string map, object list)
        {
            CheckMap(map);
            var keys = list as object[];
            if (keys == null) throw new InvalidDataException("地图点位键列表格式不符。");
            return new HashSet<string>(keys.Select(value => Key(value as string)), StringComparer.Ordinal);
        }

        private static string Key(string value)
        {
            if (string.IsNullOrWhiteSpace(value) || value.Length > 320 || value.Any(char.IsControl)) throw new InvalidDataException("点位键无效。");
            return value;
        }
        private static void CheckMap(string map)
        {
            if (!WikiClient.MapIds.Contains(map, StringComparer.Ordinal)) throw new InvalidDataException("进度中包含未知地图 " + map + "。");
        }
        private static void RequireIdentity(JsonObject json, string schema)
        {
            if (JsonFields.String(json, "schemaVersion") != schema || JsonFields.String(json, "sourcePackageVersion") != WikiClient.Version)
                throw new InvalidDataException("进度格式或版本不符，需要公测 " + WikiClient.Version + "。");
        }
        private static JsonObject Read(string file, int limit)
        {
            using (var stream = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.Read))
                return JsonFields.Parse(WikiClient.ReadLimited(stream, limit, CancellationToken.None));
        }

        private void Save(Dictionary<string, HashSet<string>> maps, List<Encounter> records)
        {
            string json = JsonFields.Serializer().Serialize(new
            {
                schemaVersion = records.Any(e => e.IsManualCompletion) ? LocalSchema : LegacyLocalSchema,
                sourcePackageVersion = WikiClient.Version,
                maps = maps.ToDictionary(p => p.Key, p => p.Value.OrderBy(v => v, StringComparer.Ordinal).ToArray()),
                minimapHidden = minimapHidden.Where(p => p.Value.Count != 0)
                    .ToDictionary(p => p.Key, p => p.Value.OrderBy(v => v, StringComparer.Ordinal).ToArray()),
                encounters = records.Where(e => !e.IsManualOnly).Select(e => new
                {
                    map = e.MapId, key = e.Key, label = e.Label, x = e.Location.X, y = e.Location.Y,
                    angle = e.Angle, scale = e.Scale, template = Convert.ToBase64String(e.Template), stage = (int)e.Stage,
                    wikiPointKey = e.WikiPointKey, ignoreChallengeCheck = e.IgnoreChallengeCheck,
                    stageBeforeManualCompletion = (int?)e.StageBeforeManualCompletion
                }).ToArray(),
                manualCompletions = records.Where(e => e.IsManualOnly).Select(e => new
                {
                    map = e.MapId, key = e.Key, label = e.Label, x = e.Location.X, y = e.Location.Y
                }).ToArray()
            });
            byte[] bytes = new UTF8Encoding(false).GetBytes(json);
            if (bytes.Length > MaxStore) throw new IOException("本机存档超过大小限制。");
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
                visibilityDirty = false;
            }
            finally { if (File.Exists(temp)) File.Delete(temp); }
        }
    }
}

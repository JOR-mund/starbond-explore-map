using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;

namespace StarbondMap
{
    internal sealed class ScannedChipo
    {
        internal readonly string Status, Description;
        internal readonly long? Remaining;

        internal ScannedChipo(string status, string description, long? remaining = null)
        {
            Status = status;
            Description = description;
            Remaining = remaining;
        }
    }

    internal static class ScannerProgress
    {
        internal const string DatabaseName = "星结进度.sqlite3";
        internal const int StoredNoReward = -2, StoredUndiscovered = -1;
        private const string DefaultProfile = "默认";
        private const int ReadOnlyUri = 0x01 | 0x40, ReadWrite = 0x02, Ok = 0, Row = 100, Done = 101, Integer = 1, Null = 5;
        private const int MaxTextBytes = 320;
        private static readonly IntPtr SqliteTransient = new IntPtr(-1);
        private static readonly Regex NumberPattern = new Regex(@"^NO\.([0-9]{1,3})([ABC]?)$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

        internal static string FindDefault()
        {
            string[] paths = InstallFolders().Select(folder => Path.Combine(folder, "output", DatabaseName))
                .Where(File.Exists).Take(2).ToArray();
            return paths.Length == 1 ? paths[0] : null;
        }

        internal static IEnumerable<string> InstallFolders()
        {
            return DriveInfo.GetDrives().Where(drive => drive.DriveType == DriveType.Fixed)
                .Select(drive => Path.Combine(drive.Name, "【蓝色星原】自动找奇波", "星结抓奇波"));
        }

        internal static Dictionary<string, ScannedChipo> Read(string file, IEnumerable<ChipoSpecies> catalog)
        {
            string path = Path.GetFullPath(file);
            var species = catalog.ToDictionary(entry => entry.Number, StringComparer.Ordinal);
            var progress = new Dictionary<string, ScannedChipo>(StringComparer.Ordinal);
            using (var source = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read))
            {
                if (source.Length > 64 * 1024 * 1024) throw new InvalidDataException("扫描记录文件过大。");
                var wal = new FileInfo(path + "-wal");
                var journal = new FileInfo(path + "-journal");
                if ((wal.Exists && wal.Length != 0) || (journal.Exists && journal.Length != 0))
                    throw new IOException("扫描记录正在更新，请等扫描结束后再刷新。");

                IntPtr database;
                int status = sqlite3_open_v2(Utf8(new Uri(path).AbsoluteUri + "?mode=ro&immutable=1"), out database, ReadOnlyUri, IntPtr.Zero);
                try
                {
                    if (status != 0 || sqlite3_db_readonly(database, Utf8("main")) != 1)
                        throw new InvalidDataException("无法以只读方式打开扫描记录。");
                    const string query = "SELECT catalogue_no, pet_name, status, remaining FROM starbond_progress " +
                        "WHERE profile='" + DefaultProfile + "' LIMIT 4097";
                    IntPtr statement;
                    status = sqlite3_prepare_v2(database, Utf8(query), -1, out statement, IntPtr.Zero);
                    try
                    {
                        if (status != 0) throw new InvalidDataException("扫描工具的记录表格式不符。");
                        int rows = 0;
                        while ((status = sqlite3_step(statement)) == Row)
                        {
                            if (++rows > 4096) throw new InvalidDataException("扫描记录条目过多。");
                            string number = NormalizeNumber(Text(statement, 0)), name = Text(statement, 1);
                            ChipoSpecies entry;
                            if (number == null || !species.TryGetValue(number, out entry) || (name != null && name != entry.Name)) continue;
                            int type = sqlite3_column_type(statement, 3);
                            long? remaining = type == Integer ? (long?)sqlite3_column_int64(statement, 3) : null;
                            if (type != Integer && type != Null) continue;
                            ScannedChipo record = Create(entry, Text(statement, 2), remaining);
                            if (record != null) progress[entry.Id] = record;
                        }
                        if (status != Done) throw new InvalidDataException("扫描记录读取中断。");
                    }
                    finally { if (statement != IntPtr.Zero) sqlite3_finalize(statement); }
                }
                finally { if (database != IntPtr.Zero) sqlite3_close(database); }
            }
            return progress;
        }

        internal static ScannedChipo Create(ChipoSpecies entry, string status, long? remaining)
        {
            string description = Describe(entry.RewardGoal, status, remaining);
            return description == null ? null : new ScannedChipo(status, description, remaining);
        }

        internal static int Encode(ScannedChipo record)
        {
            if (record.Status == "no_reward") return StoredNoReward;
            if (record.Status == "undiscovered") return StoredUndiscovered;
            return (int)record.Remaining.Value;
        }

        internal static ScannedChipo Decode(ChipoSpecies species, int value)
        {
            if (value == StoredNoReward) return Create(species, "no_reward", null);
            if (value == StoredUndiscovered) return Create(species, "undiscovered", null);
            return Create(species, value == 0 ? "completed" : "remaining", value);
        }

        internal static void WriteNew(string file, IEnumerable<ChipoSpecies> catalog, IDictionary<string, ScannedChipo> records)
        {
            string path = Path.GetFullPath(file);
            if (File.Exists(path) || Directory.Exists(path)) throw new IOException("本轮扫描需要新的记录文件。");

            var species = catalog.ToDictionary(entry => entry.Id, StringComparer.Ordinal);
            string folder = Path.GetDirectoryName(path);
            Directory.CreateDirectory(folder);
            string temporary = Path.Combine(folder, Guid.NewGuid().ToString("N") + ".tmp");
            bool ownsTemporary = false;
            try
            {
                using (new FileStream(temporary, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                    ownsTemporary = true;
                WriteDatabase(temporary, species, records);
                File.Move(temporary, path);
                ownsTemporary = false;
            }
            finally { if (ownsTemporary) File.Delete(temporary); }
        }

        private static void WriteDatabase(string path, Dictionary<string, ChipoSpecies> species, IDictionary<string, ScannedChipo> records)
        {
            IntPtr database;
            int status = sqlite3_open_v2(Utf8(path), out database, ReadWrite, IntPtr.Zero);
            int closeStatus = Ok;
            try
            {
                RequireWrite(status);
                // The temporary database keeps its rollback journal in memory to avoid a sidecar file.
                Execute(database, "PRAGMA journal_mode=MEMORY; BEGIN; CREATE TABLE starbond_progress (" +
                    "profile TEXT NOT NULL, catalogue_no TEXT NOT NULL, pet_name TEXT NOT NULL, status TEXT NOT NULL, " +
                    "remaining INTEGER, PRIMARY KEY (profile, catalogue_no))");
                const string insert = "INSERT INTO starbond_progress (profile, catalogue_no, pet_name, status, remaining) VALUES (?, ?, ?, ?, ?)";
                IntPtr statement;
                status = sqlite3_prepare_v2(database, Utf8(insert), -1, out statement, IntPtr.Zero);
                try
                {
                    RequireWrite(status);
                    foreach (var pair in records)
                    {
                        ChipoSpecies entry;
                        ScannedChipo record = pair.Value;
                        if (!species.TryGetValue(pair.Key, out entry) || record == null ||
                            Describe(entry.RewardGoal, record.Status, record.Remaining) == null)
                            throw new InvalidDataException("扫描结果包含无效的奇波条目或星结状态。");
                        BindText(statement, 1, DefaultProfile);
                        BindText(statement, 2, "NO." + entry.Number);
                        BindText(statement, 3, entry.Name);
                        BindText(statement, 4, record.Status);
                        RequireWrite(record.Remaining.HasValue ? sqlite3_bind_int64(statement, 5, record.Remaining.Value) :
                            sqlite3_bind_null(statement, 5));
                        RequireWrite(sqlite3_step(statement), Done);
                        RequireWrite(sqlite3_reset(statement));
                    }
                }
                finally { if (statement != IntPtr.Zero) sqlite3_finalize(statement); }
                Execute(database, "COMMIT");
            }
            finally { if (database != IntPtr.Zero) closeStatus = sqlite3_close(database); }
            RequireWrite(closeStatus);
        }

        private static void Execute(IntPtr database, string sql)
        {
            RequireWrite(sqlite3_exec(database, Utf8(sql), IntPtr.Zero, IntPtr.Zero, IntPtr.Zero));
        }

        private static void BindText(IntPtr statement, int index, string value)
        {
            byte[] utf8 = Utf8(value);
            int length = utf8.Length - 1;
            if (length > MaxTextBytes) throw new InvalidDataException("扫描记录的文本字段过长。");
            RequireWrite(sqlite3_bind_text(statement, index, utf8, length, SqliteTransient));
        }

        private static void RequireWrite(int status, int expected = Ok)
        {
            if (status != expected) throw new IOException("无法写入本轮图鉴扫描记录（SQLite " + status + "）。");
        }

        internal static string NormalizeNumber(string value)
        {
            Match match = NumberPattern.Match(value ?? "");
            return match.Success ? int.Parse(match.Groups[1].Value, CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture) +
                match.Groups[2].Value.ToUpperInvariant() : null;
        }

        internal static string Describe(int goal, string status, long? remaining)
        {
            if (status == "no_reward" && goal == 0 && !remaining.HasValue) return "无星结奖励";
            if (status == "undiscovered" && !remaining.HasValue) return goal == 0 ? "未发现 · 无星结奖励" : "未发现 · 配置 " + goal + " 次";
            if (goal == 0) return null;
            if (status == "completed" && remaining == 0) return "已领完 · " + goal + "/" + goal;
            if (status == "remaining" && remaining > 0 && remaining <= goal)
                return MapToolState.DescribeCatch(goal - (int)remaining.Value);
            return null;
        }

        private static byte[] Utf8(string value) { return Encoding.UTF8.GetBytes(value + "\0"); }

        private static string Text(IntPtr statement, int column)
        {
            IntPtr address = sqlite3_column_text(statement, column);
            if (address == IntPtr.Zero) return null;
            int length = sqlite3_column_bytes(statement, column);
            if (length > MaxTextBytes) throw new InvalidDataException("扫描记录的文本字段过长。");
            var bytes = new byte[length];
            Marshal.Copy(address, bytes, 0, length);
            return Encoding.UTF8.GetString(bytes);
        }

        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_open_v2(byte[] filename, out IntPtr connection, int flags, IntPtr vfs);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_db_readonly(IntPtr connection, byte[] name);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_prepare_v2(IntPtr connection, byte[] sql, int length, out IntPtr statement, IntPtr tail);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_exec(IntPtr connection, byte[] sql, IntPtr callback, IntPtr data, IntPtr error);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_bind_text(IntPtr statement, int index, byte[] data, int length, IntPtr destructor);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_bind_int64(IntPtr statement, int index, long value);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_bind_null(IntPtr statement, int index);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_reset(IntPtr statement);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_step(IntPtr statement);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern IntPtr sqlite3_column_text(IntPtr statement, int column);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_column_bytes(IntPtr statement, int column);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_column_type(IntPtr statement, int column);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern long sqlite3_column_int64(IntPtr statement, int column);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_finalize(IntPtr statement);
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_close(IntPtr connection);
    }
}

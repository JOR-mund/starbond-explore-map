using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Text;
using System.Threading;

namespace StarbondMap
{
    internal static class CatalogProgressRegression
    {
        internal static void CheckSupplement()
        {
            ChipoSpecies[] catalog = SampleCatalog();
            ChipoSpecies first = catalog[0], missing = catalog[2];
            string account = new string('A', 64), other = new string('B', 64);
            var previous = new Dictionary<string, ScannedChipo>
            {
                { first.Id, ScannerProgress.Create(first, "remaining", 4) },
                { catalog[1].Id, ScannerProgress.Create(catalog[1], "remaining", 3) },
                { catalog[3].Id, ScannerProgress.Create(catalog[3], "no_reward", null) }
            };
            var added = new Dictionary<string, ScannedChipo> { { missing.Id, ScannerProgress.Create(missing, "remaining", 2) } };
            int[] pending = MainWindow.PendingCatalogIndexes(catalog, previous);
            Require(pending.Length == 1 && pending[0] == 2, "补扫必须只定位漏项");
            Require(MainWindow.MergeSupplementRecords(account, other, previous, added) == null &&
                MainWindow.MergeSupplementRecords(account, null, previous, added) == null &&
                MainWindow.MergeSupplementRecords(null, null, previous, added) == null, "换号或账号未核实不得合并补扫结果");
            var merged = MainWindow.MergeSupplementRecords(account, account, previous, added);
            Require(merged != null && merged.Count == catalog.Length && previous.Count == 3 &&
                MainWindow.PendingCatalogIndexes(catalog, merged).Length == 0, "正常补扫应生成完整档案并保留原档案");
            var recovered = MainWindow.MergeSupplementRecords(null, null, previous, added, confirmedStandalone: true);
            Require(recovered != null && recovered.Count == catalog.Length && previous.Count == 3 &&
                MainWindow.MergeSupplementRecords(account, other, previous, added, confirmedStandalone: true) == null,
                "用户确认的历史漏项可独立合并，已知账号冲突仍须拒绝");

            string folder = Path.Combine(Path.GetTempPath(), "starbond-supplement-regression-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(folder);
            try
            {
                string statePath = Path.Combine(folder, "state.json");
                var state = new MapToolState(statePath);
                string previousPath = Archive(state, catalog, previous);
                state.ApplyCatalogScan(previousPath, account, catalog, previous);
                Guid session = state.BeginLiveRewardSession(account);
                state.SetCaught(first.Id, 4);
                Require(state.TryRecordLiveReward(session, first, 1), "应先保存已确认条目的实时修正");
                string mergedPath = Archive(state, catalog, merged);
                state.ApplyCatalogScan(mergedPath, account, catalog, added);

                var reopened = new MapToolState(statePath);
                reopened.Load();
                Guid restored = reopened.BeginLiveRewardSession(account);
                var read = ScannerProgress.Read(mergedPath, catalog);
                Require(reopened.ScannerPath == mergedPath && reopened.ScannerAccount == account &&
                    ScannerProgress.Read(previousPath, catalog).Count == 3 && read.Count == catalog.Length &&
                    read[first.Id].Remaining == 4 && read[missing.Id].Remaining == 2 &&
                    reopened.AccountScanProgress(account, missing).Remaining == 2 &&
                    reopened.Caught(first.Id) == 4 && reopened.LiveRewardProgress(restored, first).Remaining == 1,
                    "重开后须恢复合并档案和新增漏项，保留其他物种较新的手动和实时进度");

                string interruptedPath = Path.Combine(state.ScannerArchiveFolder, "星结扫描-20990101-010100-" + new string('a', 32) + ".sqlite3");
                string failedRetryPath = Path.Combine(state.ScannerArchiveFolder, "独立记录-星结扫描-20990101-010200-" + new string('b', 32) + ".sqlite3");
                ScannerProgress.WriteNew(interruptedPath, catalog, previous);
                ScannerProgress.WriteNew(failedRetryPath, catalog, added);
                Require(MainWindow.LatestNativeCatalogArchive(state.ScannerArchiveFolder) == interruptedPath,
                    "再次中断留下的零散补扫档案不能挤掉原来的续扫来源");
                string recoveredPath = Archive(state, catalog, recovered);
                state.ApplyCatalogScan(recoveredPath, null, catalog, added);
                Require(state.ScannerAccount == null && state.ScannerIsCurrentRun &&
                    ScannerProgress.Read(recoveredPath, catalog).Count == catalog.Length &&
                    state.AccountScanProgress(account, first).Remaining == 4,
                    "从旧档续扫的合并结果独立显示时，应保留原有已核实的账号读数");
            }
            finally { Directory.Delete(folder, true); }
        }

        internal static void Check()
        {
            CheckAccountEvidence();
            string folder = Path.Combine(Path.GetTempPath(), "starbond-catalog-regression-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(folder);
            try { CheckCatalogSelection(folder); CheckLegacyData(folder); CheckLiveFramePath(folder); CheckStandaloneLiveOverlay(folder); }
            finally { Directory.Delete(folder, true); }
        }

        private static void CheckAccountEvidence()
        {
            string account = new string('A', 64), different = new string('B', 64);
            var evidence = new MainWindow.ScanAccountEvidence();
            Require(!evidence.Observe(account) && !evidence.Observe(account) && !evidence.Observe(null) &&
                !evidence.Observe(account) && !evidence.Observe(account) && evidence.Observe(account), "账号标记须经三份连续有效读数确认");
            var conflicted = new MainWindow.ScanAccountEvidence();
            Require(!conflicted.Observe(account) && !conflicted.Observe(different) && conflicted.Conflicting &&
                !conflicted.Observe(different) && !conflicted.Observe(different), "同一验证阶段中的不同账号标记不得合并");
            Require(MainWindow.ScanAccountEvidence.Match(account, account) == account &&
                MainWindow.ScanAccountEvidence.Match(account, different) == null &&
                MainWindow.ScanAccountEvidence.Match(account, null) == null &&
                MainWindow.ScanAccountEvidence.Match(null, account) == null, "扫描两端都须证实是同一游戏账号");
        }

        private static void CheckCatalogSelection(string folder)
        {
            ChipoSpecies[] catalog = SampleCatalog();
            ChipoSpecies first = catalog[0], second = catalog[1], unknown = catalog[2], noReward = catalog[3];
            string account = new string('A', 64), other = new string('B', 64);
            string statePath = Path.Combine(folder, "state.json");
            var state = new MapToolState(statePath);
            state.SetCaught(first.Id, 5);
            Guid session = state.BeginLiveRewardSession(account);
            Require(state.Caught(first.Id) == null && state.UnverifiedCaught(first.Id) == 5, "核实账号不可继承本机无归属手动次数");

            var initial = new Dictionary<string, ScannedChipo>
            {
                { first.Id, ScannerProgress.Create(first, "remaining", 4) },
                { second.Id, ScannerProgress.Create(second, "remaining", 3) },
                { noReward.Id, ScannerProgress.Create(noReward, "no_reward", null) }
            };
            string firstPath = Archive(state, catalog, initial);
            state.ApplyCatalogScan(firstPath, account, catalog, initial);
            state.SetCaught(first.Id, 4);
            state.SetCaught(second.Id, 5);
            Require(state.TryRecordLiveReward(session, first, 2) && state.TryRecordLiveReward(session, second, 1), "实时读数须写入当前已核实账号");

            var partial = new Dictionary<string, ScannedChipo> { { second.Id, ScannerProgress.Create(second, "remaining", 5) } };
            string partialPath = Archive(state, catalog, partial);
            using (var stop = new CancellationTokenSource())
            {
                stop.Cancel();
                try { state.ApplyCatalogScan(partialPath, account, catalog, partial, stop.Token); }
                catch (OperationCanceledException) { }
                Require(state.ScannerPath == firstPath && state.LiveRewardProgress(session, second).Remaining == 1,
                    "中止的扫描只保留本轮单独档案，上次图鉴和实时读数继续可用");
            }
            using (File.Open(statePath, FileMode.Open, FileAccess.Read, FileShare.Read))
            {
                bool failed = false;
                try { state.ApplyCatalogScan(partialPath, account, catalog, partial); }
                catch (IOException) { failed = true; }
                Require(failed && state.ScannerPath == firstPath && state.Caught(second.Id) == 5 &&
                    state.LiveRewardProgress(session, second).Remaining == 1, "写盘失败时整组进度和选中档案须一起回退");
            }

            state.ApplyCatalogScan(partialPath, account, catalog, partial);
            var reopened = new MapToolState(statePath);
            reopened.Load();
            Guid verified = reopened.BeginLiveRewardSession(account);
            Require(reopened.ScannerPath == partialPath && reopened.ScannerAccount == account &&
                ScannerProgress.Read(partialPath, catalog).Count == 1 &&
                reopened.AccountScanProgress(account, first).Remaining == 4 && reopened.LiveRewardProgress(verified, first).Remaining == 2 &&
                reopened.AccountScanProgress(account, second).Remaining == 5 && reopened.LiveRewardProgress(verified, second) == null &&
                reopened.Caught(first.Id) == 4 && reopened.Caught(second.Id) == null &&
                reopened.AccountScanProgress(account, unknown) == null && reopened.AccountScanProgress(account, noReward).Status == "no_reward",
                "重开须恢复同账号按精确物种校正的结果，保留缺失条目的实时、手动与静态状态");

            Guid switched = reopened.BeginLiveRewardSession(other);
            Require(reopened.AccountScanProgress(other, first) == null && reopened.Caught(first.Id) == null &&
                reopened.LiveRewardProgress(switched, first) == null && !reopened.HasUnverifiedLiveReward(first.Id) &&
                !reopened.TryRecordLiveReward(verified, first, 1),
                "换号须隔离图鉴、手动、实时记录和延迟结果");
            Require(reopened.TryRecordLiveReward(switched, first, 3), "另一账号可独立保存同一物种");
            string isolatedPath = Archive(reopened, catalog, partial);
            reopened.ApplyCatalogScan(isolatedPath, null, catalog, partial);
            Require(reopened.ScannerIsCurrentRun && reopened.ScannerAccount == null &&
                reopened.AccountScanProgress(other, second) == null && reopened.LiveRewardProgress(switched, first).Remaining == 3,
                "未知账号扫描须独立应用，保留其他已核实账号进度");
            using (File.Open(statePath, FileMode.Open, FileAccess.Read, FileShare.Read))
            {
                bool failed = false;
                try { reopened.TryRecordLiveReward(switched, first, 2); }
                catch (IOException) { failed = true; }
                Require(failed && reopened.ScannerIsCurrentRun && reopened.ScannerPath == isolatedPath &&
                    reopened.LiveRewardProgress(switched, first).Remaining == 3, "新到账保存失败时继续显示原独立扫描");
            }
            Require(reopened.TryRecordLiveReward(switched, first, 2) && reopened.ScannerIsCurrentRun &&
                reopened.ScannerPath == isolatedPath && File.Exists(isolatedPath) && reopened.AccountScanProgress(other, second) == null &&
                reopened.LiveRewardProgress(switched, first).Remaining == 2, "独立扫描后新到账应保留扫描视图和原档案");

            reopened.SetScannerPath(firstPath);
            switched = reopened.BeginLiveRewardSession(other);
            Require(reopened.TryRecordLiveReward(switched, first, 1) && reopened.ScannerPath == firstPath,
                "手选档案期间的合法到账仍会保存，显式选择的历史档案继续显示");
            Require(reopened.HistoricalScannerSelected && reopened.ScannerAccount == null &&
                reopened.AccountScanProgress(account, second).Remaining == 5, "手选档案不可回写已核实账号的图鉴");
            reopened.ReturnToCurrentScannerProgress();
            Require(reopened.ScannerPath == null && !reopened.HistoricalScannerSelected && File.Exists(firstPath), "返回当前账号保留历史档案");
            var currentView = new MapToolState(statePath);
            currentView.Load();
            Require(currentView.ScannerPath == null && !currentView.HistoricalScannerSelected, "重开应保持返回当前账号的选择");
            verified = reopened.BeginLiveRewardSession(account);
            Require(reopened.LiveRewardProgress(verified, first).Remaining == 2, "切回同账号能读到此前保留的实时进度");
        }

        private static void CheckLegacyData(string folder)
        {
            ChipoSpecies species = SampleCatalog()[0];
            string path = Path.Combine(folder, "legacy.json");
            string account = new string('C', 64);
            File.WriteAllText(path, JsonFields.Serializer().Serialize(new
            {
                schemaVersion = "starbond-map-tools/1", sourcePackageVersion = WikiClient.Version,
                catches = new Dictionary<string, int> { { species.Id, 3 } }, aerial = new string[0],
                scannerPath = Path.Combine(folder, "legacy.sqlite3"), liveRewardSession = Guid.NewGuid().ToString("N"),
                liveRewardAccount = account, liveRewardCounts = new Dictionary<string, int> { { species.Id, 1 } }
            }));
            var state = new MapToolState(path);
            state.Load();
            Require(state.ScannerAccount == null && !state.ScannerIsCurrentRun && state.Caught(species.Id) == 3,
                "旧扫描和旧手动进度仍可检查，不能推定为已验证账号");
            Guid verified = state.BeginLiveRewardSession(account);
            Require(state.LiveRewardProgress(verified, species).Remaining == 4 && state.Caught(species.Id) == null,
                "旧实时记录仅在原有账号标记重新核实后恢复");
            Require(File.ReadAllText(path).Contains("starbond-map-tools/1"), "读旧档本身不升级版本");
            state.SetCaught(species.Id, 2);
            Require(File.ReadAllText(path).Contains("starbond-map-tools/2"), "账号数据实际写入时升级档案格式，保护新增字段");
        }

        private static void CheckLiveFramePath(string folder)
        {
            ChipoSpecies species = SampleCatalog()[0];
            string account = new string('D', 64), other = new string('E', 64);
            string windowFolder = Path.Combine(folder, "frame-replay");
            string statePath = Path.Combine(windowFolder, "map-tools.json");
            var blank = new ChipoRewardFrame(false, false, null);
            var marker = new ChipoRewardFrame(false, false, null, account);
            var change = new ChipoRewardFrame(false, false, null, other);
            var reward = new ChipoRewardFrame(false, true, new ChipoRewardNotice(species, 3));
            var later = new ChipoRewardFrame(false, true, new ChipoRewardNotice(species, 2));
            using (var window = new MainWindow(Path.Combine(windowFolder, "progress.json")))
            {
                window.ApplyLiveRewardFrame(null, marker, 100);
                window.ApplyLiveRewardFrame(null, blank, 200);
                window.ApplyLiveRewardFrame(null, marker, 300);
                window.ApplyLiveRewardFrame(null, blank, 400);
                window.ApplyLiveRewardFrame(null, marker, 500);
                window.ApplyLiveRewardFrame(null, reward, 600);
                window.ApplyLiveRewardFrame(null, reward, 700);
                var state = new MapToolState(statePath);
                state.Load();
                Require(state.LiveRewardProgress(state.BeginLiveRewardSession(account), species) == null,
                    "零散账号标记不能给真实到账绑定账号");

                window.ApplyLiveRewardFrame(null, marker, 800);
                window.ApplyLiveRewardFrame(null, marker, 900);
                window.ApplyLiveRewardFrame(null, marker, 1000);
                Guid reopenedAccount = state.BeginLiveRewardSession(account);
                ScannedChipo pending = window.DisplayPendingSessionChipoReward(species);
                Require(pending != null && pending.Remaining == 3 &&
                    state.LiveRewardProgress(reopenedAccount, species) == null &&
                    state.PendingSessionLiveReward(reopenedAccount, species) == null && !state.HasUnverifiedLiveReward(species.Id),
                    "首次核实账号后，先到账的匿名进度仍在同一会话可核对，未归入账号或另一会话");
                window.ApplyLiveRewardFrame(null, blank, 1100);
                window.ApplyLiveRewardFrame(null, reward, 1200);
                window.ApplyLiveRewardFrame(null, reward, 1300);
                state.Load();
                Require(state.LiveRewardProgress(state.BeginLiveRewardSession(account), species).Remaining == 3,
                    "到账帧缺 UID 时可使用同一账号近期的画面证据");

                window.ApplyLiveRewardFrame(null, blank, 4300);
                window.ApplyLiveRewardFrame(null, blank, 4400);
                window.ApplyLiveRewardFrame(null, later, 4500);
                window.ApplyLiveRewardFrame(null, later, 4600);
                state.Load();
                Require(state.LiveRewardProgress(state.BeginLiveRewardSession(account), species).Remaining == 3 &&
                    window.DisplayPendingSessionChipoReward(species).Remaining == 2,
                    "过期账号证据的到账暂存于本会话，不覆盖已核实进度");

                window.ApplyLiveRewardFrame(null, change, 4700);
                window.ApplyLiveRewardFrame(null, change, 4800);
                window.ApplyLiveRewardFrame(null, change, 4900);
                window.ApplyLiveRewardFrame(null, blank, 5000);
                window.ApplyLiveRewardFrame(null, later, 5100);
                window.ApplyLiveRewardFrame(null, later, 5200);
                state.Load();
                Require(state.LiveRewardProgress(state.BeginLiveRewardSession(other), species).Remaining == 2 &&
                    state.LiveRewardProgress(state.BeginLiveRewardSession(account), species).Remaining == 3 &&
                    window.DisplayPendingSessionChipoReward(species) == null,
                    "切号后新到账只更新新账号");
                window.ApplyLiveRewardFrame(null, blank, 15000);
                Require(!window.CanEditManualChipoProgress, "长期收不到当前账号证据时暂停按该账号保存手动修正");
                window.ApplyLiveRewardFrame(null, change, 15100);
                Require(window.CanEditManualChipoProgress, "已核实账号的证据恢复后可继续手动修正");

                window.ApplyLiveRewardFrame(null, blank, 18000);
                window.ApplyLiveRewardFrame(null, blank, 18100);
                window.ApplyLiveRewardFrame(null, reward, 18200);
                window.ApplyLiveRewardFrame(null, reward, 18300);
                Require(window.DisplayPendingSessionChipoReward(species) != null, "同一会话的新匿名提示可核对");
                window.ApplyLiveRewardFrame(null, new ChipoRewardFrame(true, false, null), 18400);
                Require(window.DisplayPendingSessionChipoReward(species) == null, "登录画面应结束匿名到账所属的会话");
            }
        }

        private static void CheckStandaloneLiveOverlay(string folder)
        {
            ChipoSpecies[] catalog = SampleCatalog();
            ChipoSpecies first = catalog[0], second = catalog[1];
            string windowFolder = Path.Combine(folder, "standalone-overlay");
            using (var window = new MainWindow(Path.Combine(windowFolder, "progress.json")))
            {
                const BindingFlags fields = BindingFlags.Instance | BindingFlags.NonPublic;
                Type windowType = typeof(MainWindow);
                var state = (MapToolState)windowType.GetField("mapTools", fields).GetValue(window);
                windowType.GetField("mapToolsReady", fields).SetValue(window, true);
                string account = new string('F', 64);
                Guid savedSession = state.BeginLiveRewardSession(account);
                Require(state.TryRecordLiveReward(savedSession, first, 2), "应先保存旧会话中已核实账号的到账");
                state.EndLiveRewardSession();
                var scan = new Dictionary<string, ScannedChipo>
                {
                    { first.Id, ScannerProgress.Create(first, "remaining", 1) },
                    { second.Id, ScannerProgress.Create(second, "remaining", 2) }
                };
                string path = Archive(state, catalog, scan);
                state.ApplyCatalogScan(path, null, catalog, scan);
                windowType.GetField("scannerProgress", fields).SetValue(window, scan);
                windowType.GetField("scannerLoadedPath", fields).SetValue(window, path);
                MethodInfo needs = windowType.GetMethod("NeedsStarbonds", fields, null, new[] { typeof(ChipoSpecies) }, null);
                Func<ChipoSpecies, bool> visible = species => (bool)needs.Invoke(window, new object[] { species });
                Require(visible(first) && visible(second), "独立扫描中的两只奇波应先进入待补齐");

                var blank = new ChipoRewardFrame(false, false, null);
                var completed = new ChipoRewardFrame(false, true, new ChipoRewardNotice(first, 0));
                var remaining = new ChipoRewardFrame(false, true, new ChipoRewardNotice(second, 1));
                window.ApplyLiveRewardFrame(null, blank, 100);
                window.ApplyLiveRewardFrame(null, blank, 200);
                window.ApplyLiveRewardFrame(null, completed, 300);
                window.ApplyLiveRewardFrame(null, completed, 400);
                Require(!visible(first) && visible(second) && state.ScannerPath == path,
                    "首笔实时到账只移除已经领完的奇波，保留其他待补齐条目和扫描档案");

                window.ApplyLiveRewardFrame(null, blank, 500);
                window.ApplyLiveRewardFrame(null, blank, 600);
                window.ApplyLiveRewardFrame(null, remaining, 700);
                window.ApplyLiveRewardFrame(null, remaining, 800);
                Require(!visible(first) && visible(second) && window.DisplayPendingSessionChipoReward(second).Remaining == 1 &&
                    ScannerProgress.Read(path, catalog)[second.Id].Remaining == 2, "连续到账应更新对应奇波的显示，并保留原扫描读数");

                var marker = new ChipoRewardFrame(false, false, null, account);
                window.ApplyLiveRewardFrame(null, marker, 900);
                window.ApplyLiveRewardFrame(null, marker, 1000);
                window.ApplyLiveRewardFrame(null, marker, 1100);
                Require(!visible(first) && window.DisplayPendingSessionChipoReward(first).Remaining == 0,
                    "账号核实后，较旧的已归属读数不能覆盖本会话刚确认的完成状态");

                var last = new ChipoRewardFrame(false, true, new ChipoRewardNotice(second, 0));
                window.ApplyLiveRewardFrame(null, blank, 1200);
                window.ApplyLiveRewardFrame(null, blank, 1300);
                window.ApplyLiveRewardFrame(null, last, 1400);
                window.ApplyLiveRewardFrame(null, last, 1500);
                Require(!visible(first) && !visible(second) && window.DisplayPendingSessionChipoReward(second) == null,
                    "同一奇波的新一笔已核实到账应接替本会话先前的待核对读数");

                var reopened = new MapToolState(Path.Combine(windowFolder, "map-tools.json"));
                reopened.Load();
                Require(reopened.ScannerPath == path && reopened.ScannerIsCurrentRun &&
                    reopened.PendingSessionLiveReward(reopened.BeginLiveRewardSession(), first) == null,
                    "重开应保留图鉴，旧会话的匿名到账继续遵循会话隔离");

                var different = new ChipoRewardFrame(false, false, null, new string('E', 64));
                using (File.Open(Path.Combine(windowFolder, "map-tools.json"), FileMode.Open, FileAccess.Read, FileShare.Read))
                {
                    window.ApplyLiveRewardFrame(null, different, 1600);
                    window.ApplyLiveRewardFrame(null, different, 1700);
                    window.ApplyLiveRewardFrame(null, different, 1800);
                    Require(state.ScannerPath == path && !visible(second),
                        "换号时若暂时无法更新存档选项，应停止使用原账号的图鉴读数");
                }
                typeof(MainWindow).GetMethod("ReturnToCurrentChipoProgress", fields).Invoke(window, null);
                Require(state.ScannerPath == null && File.Exists(path) && window.DisplayPendingSessionChipoReward(first) == null,
                    "确认换号后应返回当前账号视图，并保留上一个会话的扫描档案");
            }
        }

        private static string Archive(MapToolState state, ChipoSpecies[] catalog, IDictionary<string, ScannedChipo> records)
        {
            string path = state.NewScannerPath();
            ScannerProgress.WriteNew(path, catalog, records);
            return path;
        }

        private static ChipoSpecies[] SampleCatalog()
        {
            string json = "{\"schemaVersion\":\"starbond-chipo-catalog/1\",\"sourcePackageVersion\":\"" + WikiClient.Version +
                "\",\"items\":[" + Entry("500001", "1A", 5) + "," + Entry("500002", "1B", 5) + "," +
                Entry("500003", "2", 5) + "," + Entry("500004", "3", 0) + "]}";
            return ChipoSpecies.ParseCatalog(JsonFields.Parse(Encoding.UTF8.GetBytes(json)));
        }

        private static string Entry(string id, string number, int reward)
        {
            return "{\"id\":\"" + id + "\",\"number\":\"" + number + "\",\"name\":\"测试奇波\",\"rewardGoal\":" + reward +
                ",\"regions\":[],\"spawnRegions\":[],\"habitats\":[]}";
        }

        private static void Require(bool condition, string expectation)
        {
            if (!condition) throw new InvalidOperationException(expectation);
        }
    }
}

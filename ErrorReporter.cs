using System.Net.Http;
using System.Security.Cryptography;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace HotCPU
{
    /// <summary>
    /// What leaves the PC for one error. The privacy page (website/privacy.html) lists every
    /// field; change both together.
    /// </summary>
    internal sealed record ErrorReport(
        string AppVersion, string WindowsVersion, string RuntimeVersion,
        string Area, string Context, string ErrorType, string Message, string Stack);

    /// <summary>
    /// Sends errors that HotCPU caught to hotcpu.github.rocks, but only when the user allowed it.
    /// The Store reports only errors that end the app; the ones caught here would stay in the log.
    /// The same error is sent at most once a day, and there is a limit for all of them together.
    /// </summary>
    internal sealed class ErrorReporter
    {
        internal const int MaxPerDay = 10;
        private const int MaxPending = 5;
        internal static readonly TimeSpan RepeatInterval = TimeSpan.FromDays(1);
        /// <summary>After a report that did not arrive, for example without a network.</summary>
        internal static readonly TimeSpan RetryInterval = TimeSpan.FromHours(1);

        /// <summary>Null in tests, tools and the GPU worker: nothing is ever sent from there.</summary>
        public static ErrorReporter? Current { get; private set; }

        private readonly AppSettings _settings;
        private readonly string _historyPath;
        private readonly Func<ErrorReport, Task<bool>> _send;
        private readonly Func<DateTime> _utcNow;
        private readonly object _lock = new();
        private readonly Dictionary<string, ErrorReport> _pending = new();
        private readonly Dictionary<string, DateTime> _nextAllowed;
        private readonly List<Task> _running = new();

        internal ErrorReporter(AppSettings settings, string historyPath, Func<ErrorReport, Task<bool>> send, Func<DateTime> utcNow)
        {
            _settings = settings;
            _historyPath = historyPath;
            _send = send;
            _utcNow = utcNow;
            _nextAllowed = LoadHistory();
        }

        public static void Start(AppSettings settings)
        {
            string folder = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "HotCPU");
            Current = new ErrorReporter(settings, Path.Combine(folder, "error-reports.json"), ErrorReportClient.SendAsync, () => DateTime.UtcNow);
        }

        /// <summary>An error happened and the user was never asked whether it may be sent.</summary>
        public bool NeedsPermission
        {
            get { lock (_lock) return _pending.Count > 0 && !_settings.SendErrorReports && !_settings.ErrorReportsOffered; }
        }

        /// <summary>The user's answer to the question. Yes also sends the errors that led to it.</summary>
        public void Answer(bool allow)
        {
            List<KeyValuePair<string, ErrorReport>> waiting;
            lock (_lock)
            {
                _settings.ErrorReportsOffered = true;
                _settings.SendErrorReports = allow;
                waiting = _pending.ToList();
                _pending.Clear();
            }
            _settings.Save();
            if (allow)
                foreach (var (key, report) in waiting) Send(key, report);
        }

        /// <summary>Called for every logged error, on any thread. Never throws.</summary>
        public void Add(string area, string context, Exception ex)
        {
            try
            {
                if (IsExpected(ex)) return;
                var report = CreateReport(area, context, ex);
                string key = GetKey(report);
                if (_settings.SendErrorReports) { Send(key, report); return; }
                lock (_lock)
                {
                    if (!_settings.ErrorReportsOffered && _pending.Count < MaxPending) _pending.TryAdd(key, report);
                }
            }
            catch
            {
                // Reporting an error must not cause another one.
            }
        }

        /// <summary>Waits for reports on their way. For errors that end the app.</summary>
        public void Flush(TimeSpan timeout)
        {
            Task[] running;
            lock (_lock) running = _running.ToArray();
            try { Task.WaitAll(running, timeout); } catch (AggregateException) { }
        }

        private void Send(string key, ErrorReport report)
        {
            var now = _utcNow();
            lock (_lock)
            {
                // A time too far ahead means that the clock was wrong then.
                foreach (var old in _nextAllowed.Where(e => e.Value <= now || e.Value - now > RepeatInterval).ToList())
                    _nextAllowed.Remove(old.Key);
                if (_nextAllowed.ContainsKey(key) || _nextAllowed.Count >= MaxPerDay) return;
                _nextAllowed[key] = now + RepeatInterval;
                SaveHistory();
                _running.RemoveAll(t => t.IsCompleted);
                _running.Add(Task.Run(() => SendAsync(key, report)));
            }
        }

        private async Task SendAsync(string key, ErrorReport report)
        {
            bool sent;
            try { sent = await _send(report).ConfigureAwait(false); }
            catch (Exception ex)
            {
                // Info: an error here would be reported again.
                DebugLog.Info("Report", $"An error report could not be sent: {ex.GetType().Name}: {ex.Message}");
                sent = false;
            }
            if (sent) return;
            lock (_lock)
            {
                _nextAllowed[key] = _utcNow() + RetryInterval;
                SaveHistory();
            }
        }

        private Dictionary<string, DateTime> LoadHistory()
        {
            try
            {
                if (File.Exists(_historyPath))
                    return JsonSerializer.Deserialize<Dictionary<string, DateTime>>(File.ReadAllText(_historyPath)) ?? new();
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException) { }
            return new();
        }

        private void SaveHistory()
        {
            try { File.WriteAllText(_historyPath, JsonSerializer.Serialize(_nextAllowed)); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { } // Still known until HotCPU ends.
        }

        /// <summary>No network, a timeout, or a Windows approval that the user refused: nothing to fix in HotCPU.</summary>
        internal static bool IsExpected(Exception ex) => Chain(ex).Any(e =>
            e is HttpRequestException or OperationCanceledException or TimeoutException or System.Net.Sockets.SocketException
            || e is System.ComponentModel.Win32Exception { NativeErrorCode: 1223 });

        private static IEnumerable<Exception> Chain(Exception ex)
        {
            int depth = 0;
            for (Exception? e = ex; e != null && depth < 5; e = e.InnerException, depth++) yield return e;
        }

        internal static ErrorReport CreateReport(string area, string context, Exception ex)
        {
            var chain = Chain(ex).ToList();
            // Some callers put the whole exception into the text; its first line is the context.
            string firstLine = context.Split('\n')[0];
            return new ErrorReport(
                AppVersion.Display,
                Environment.OSVersion.Version.ToString(),
                Environment.Version.ToString(),
                Cut(area, 40),
                Cut(Redact(firstLine), 300),
                Cut(string.Join(" > ", chain.Select(e => e.GetType().FullName)), 300),
                Cut(string.Join("\n", chain.Select(e => $"0x{e.HResult:X8} {Redact(e.Message)}")), 1500),
                // Names of methods only. Not the names of the PC and the user: they could be part of a method's name.
                Cut(string.Join("\n---\n", chain.Select(e => RemovePaths(e.StackTrace ?? "")).Where(s => s.Length > 0)), 6000));
        }

        /// <summary>The same error at the same place, whatever its text says.</summary>
        internal static string GetKey(ErrorReport r)
        {
            string place = r.Stack.Length > 0 ? r.Stack : r.Context;
            return Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes($"{r.AppVersion}\n{r.Area}\n{r.ErrorType}\n{place}")))[..32];
        }

        internal static string Redact(string text) => Redact(text, Environment.UserName, Environment.UserDomainName, Environment.MachineName);

        /// <summary>Takes out what could tell who the user is: file paths, mail addresses, account IDs and the given names.</summary>
        internal static string Redact(string text, params string[] names)
        {
            text = RemovePaths(text);
            text = Regex.Replace(text, @"[^\s'""<>]+@[^\s'""<>]+", "<mail>");
            text = Regex.Replace(text, @"S-1-[\d-]+", "<account>");
            foreach (string name in names.Where(n => !string.IsNullOrWhiteSpace(n)))
                text = Regex.Replace(text, $@"(?<!\w){Regex.Escape(name)}(?!\w)", "<name>", RegexOptions.IgnoreCase);
            return text;
        }

        // A path may contain spaces, so everything up to a character that no path can have goes with it.
        private static string RemovePaths(string text) =>
            Regex.Replace(text, @"(?:(?<![A-Za-z])[A-Za-z]:[\\/]|\\\\)[^'""<>|:*?\r\n]*", "<path>");

        private static string Cut(string text, int max) => text.Length <= max ? text : text[..max];
    }

    internal static class ErrorReportClient
    {
        private const string Url = "https://hotcpu.github.rocks/api/errors";
        internal const string DetailsPage = "https://hotcpu.github.rocks/privacy.html#error-reports";

        private static readonly HttpClient Http = new() { Timeout = TimeSpan.FromSeconds(12) };

        private static readonly JsonSerializerOptions Options = new(JsonSerializerDefaults.Web)
        {
            Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping, // Stack traces are full of < and >.
        };

        internal static string ToJson(ErrorReport report) => JsonSerializer.Serialize(report, Options);

        public static async Task<bool> SendAsync(ErrorReport report)
        {
            using var content = new StringContent(ToJson(report), Encoding.UTF8, "application/json");
            using var response = await Http.PostAsync(Url, content).ConfigureAwait(false);
            if (!response.IsSuccessStatusCode) DebugLog.Info("Report", $"The server refused an error report: HTTP {(int)response.StatusCode}");
            return response.IsSuccessStatusCode;
        }

        public static void OpenDetails()
        {
            try { System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(DetailsPage) { UseShellExecute = true })?.Dispose(); }
            catch (Exception ex) { DebugLog.Error("Report", "Opening the privacy page failed", ex); }
        }
    }
}

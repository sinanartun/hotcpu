using System;
using System.Collections.Concurrent;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Threading;
using LibreHardwareMonitor.Hardware;

namespace HotCPU
{
    /// <summary>
    /// The process started by <see cref="GpuSensorProcess"/>
    /// (<c>HotCPU.exe --gpu-worker</c>). It has no window and answers each line
    /// on stdin with the current GPU sensors as one line of JSON.
    /// </summary>
    internal static class GpuSensorWorker
    {
        private const uint SEM_FAILCRITICALERRORS = 0x0001;
        private const uint SEM_NOGPFAULTERRORBOX = 0x0002;

        [DllImport("kernel32.dll")]
        private static extern uint SetErrorMode(uint mode);

        public static void Run() => Run(TemperatureService.CreateForGpuWorker, TemperatureService.IsGpu);

        /// <param name="create">Called once somebody is there to notice the end of this process.</param>
        internal static void Run(Func<TemperatureService> create, Func<HardwareType, bool> wanted)
        {
            // A driver crash here is expected and handled by HotCPU: no dialog.
            SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);

            using var stdin = new StreamReader(Console.OpenStandardInput(), Encoding.UTF8);
            using var stdout = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { AutoFlush = true };
            using var requests = new BlockingCollection<bool>();

            // stdin is read on its own thread, so the end of HotCPU is noticed
            // even while a driver call hangs.
            var reader = new Thread(() =>
            {
                try
                {
                    while (stdin.ReadLine() != null) requests.Add(true);
                }
                catch (IOException) { }
                requests.CompleteAdding();
                Thread.Sleep(3000);
                Process.GetCurrentProcess().Kill();
            })
            { IsBackground = true };
            reader.Start();

            using var service = create();
            foreach (var _ in requests.GetConsumingEnumerable())
            {
                var hardware = service.ReadOnce(wanted).Select(h => new GpuHardwareData(
                    h.Name, h.Icon, h.Type,
                    h.Sensors
                        // JSON has no NaN or infinity, and they mean "no value".
                        .Where(s => float.IsFinite(s.Value))
                        .Select(s => new GpuSensorData(s.Name, s.Value, s.Type, s.Unit, s.Identifier))
                        .ToList()));
                try { stdout.WriteLine(JsonSerializer.Serialize(hardware)); }
                catch (IOException) { break; }
            }
        }
    }
}

using System;
using System.Text;

namespace FishPointCheck
{
    // Shared by Check and Catch. The same trace can be split across writes.
    internal sealed class NetTrace
    {
        public int Lines, Bytes;
        public bool Candidate { get { return trace && Lines == 9 && Bytes == 660; } }
        bool active, trace;
        public void Reset() { active = false; }
        public bool Feed(string value)
        {
            if (value == "UsePodsak 00") {
                Lines = Bytes = 0;
                active = trace = true;
            }
            if (!active) return false;
            Lines++;
            Bytes += Encoding.UTF8.GetByteCount(value) + 2;
            if (Lines == 2) trace &= value.StartsWith("UnityEngine.DebugLogHandler:", StringComparison.Ordinal);
            if (Lines == 3) trace &= value.StartsWith("UnityEngine.Logger:", StringComparison.Ordinal);
            if (Lines == 4) trace &= value.StartsWith("UnityEngine.Debug:", StringComparison.Ordinal);
            if (Lines == 6) trace &= value.StartsWith("RF4.Client.FishingScene.Fisher:", StringComparison.Ordinal);
            if (value.Length > 0) {
                if (Lines >= 24) Reset();
                return false;
            }
            Reset();
            return true;
        }
    }
}

// Frame Warp: a ReShade add-on that warps each frame of a game that uses
// NVIDIA Streamline (DLSS) with NVIDIA's own Reflex 2 Frame Warp runtime
// (nvngx_latewarp.dll), right before the frame is presented.
//
// What it takes from the game, without changing any of it:
//   - the camera each frame was drawn with (slSetConstants),
//   - the frame's depth (the buffer tagged as depth, copied on the game's own
//     command list when the game evaluates DLSS),
//   - which frame is being presented (the PCL markers),
//   - the mouse as the game reads it (GetRawInputData).
// The game does not tell Streamline the next frame's camera before a frame is
// presented, so where the camera looks at the present is worked out from the
// mouse: the turn a mouse count makes is measured from the game's own cameras
// all the time, and a frame is only warped while those measurements predict
// the game's next camera (the game is in first person and the mouse turns it).
//
// The warp turns the picture and, with "Movement in the warp" ticked in the
// menu, moves it to where the newest camera the game has made stands (the
// way NVIDIA's plugin does it: the game's next camera, nothing guessed ahead;
// only in a game whose hand-over of the camera is known). A pixel the warp
// cannot fill is NVIDIA's to fill. There is no guard band.
//
// Six things here are the add-on's own and not NVIDIA's:
//
// Drawing ahead (the menu's slider, or Page Up / Page Down; kept in
// framewarp-ahead.txt next to the add-on; only in a game whose hand-over of
// the camera is known: Cyberpunk 2077): the one thing that is changed in the
// game. The camera the game hands to its renderer is turned on to where the
// mouse is foretold to point when the card runs the warp of the frame: by the
// reports that have come and the game has not read, and by the mouse's speed
// over the last few milliseconds for the time until then. The game's own
// camera (where it aims and shoots) is not touched. The warp then has only
// the rest to make up.
//
// Input delay (the menu's slider; 0, off, unless set): the warp is aimed where
// the mouse pointed so many milliseconds ago and not where it points now, for
// a smaller warp and a later turn. See g_input_delay_ms.
//
// Extra frames (the menu's slider; 0, off, unless set): the game's newest
// finished frame is warped again to where the mouse points by then and shown
// on a window of the add-on's own over the game's, a number of times before
// the game's next frame. NVIDIA's Frame Warp in THE FINALS warps each frame
// once. See "Frames of the add-on's own, between the game's" below.
//
// Holding the game's frames back while those extra frames are shown: see
// g_layer_test.
//
// Frame generation under the warp (the menu's box; off unless ticked): the
// game's DLSS Frame Generation is let run, and every picture it shows is
// warped, the ones it made too. NVIDIA says Frame Warp is not compatible with
// Frame Generation; this is an experiment. Generating the frames is NVIDIA's
// (the game's own nvngx_dlssg.dll); which camera a made picture is warped
// from, how its aim is spaced, and its picture without the HUD are the
// add-on's. No extra frames while it runs. See g_fg_test.
//
// A look at the warp itself (the menu's Advanced part; nothing of it is kept
// from one run to the next): one frame frozen and warped at every present, a
// wider camera for the warp alone, and black where NVIDIA's runtime had
// nothing to warp. See "A look at the warp itself" below. And a record of the
// mouse and the frames, which changes nothing: see rec.
//
// F10 switches the warp on and off (a high beep: on, a low one: off).

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#define ImTextureID ImU64
#include <imgui.h>
#include <reshade.hpp>
#include <d3d12.h>
#include <dxgi1_6.h>
#include <intrin.h>
#include <d3dcompiler.h>
#include <share.h>
#include <tlhelp32.h>
#include <wrl/client.h>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <deque>
#include <memory>
#include <mutex>
#include <string>
#include <vector>

#include "latewarp.h"
#pragma comment(lib, "gdi32.lib")

using Microsoft::WRL::ComPtr;

// --- Streamline's structures, as its headers (2.x) lay them out ------------

namespace sl
{
	struct BaseStructure
	{
		BaseStructure *next;
		GUID type;
		size_t version;
	};

	struct FrameToken
	{
		virtual operator uint32_t() const = 0;
	};

	struct ViewportHandle
	{
		BaseStructure base;
		uint32_t value;
	};

	struct Resource
	{
		BaseStructure base;
		char type;
		void *native;
		void *memory;
		void *view;
		uint32_t state;
		uint32_t width;
		uint32_t height;
		uint32_t native_format;
		uint32_t mip_levels;
		uint32_t array_layers;
		uint64_t gpu_virtual_address;
		uint32_t flags;
		uint32_t usage;
		uint16_t internal_flags;
		uint16_t reserved;
	};

	struct Extent
	{
		uint32_t top, left, width, height;
	};

	struct ResourceTag
	{
		BaseStructure base;
		Resource *resource;
		uint32_t type;
		uint32_t lifecycle;
		Extent extent;
	};

	struct Constants
	{
		BaseStructure base;
		float camera_view_to_clip[16];
		float clip_to_camera_view[16];
		float clip_to_lens_clip[16];
		float clip_to_prev_clip[16];
		float prev_clip_to_clip[16];
		float jitter_offset[2];
		float mvec_scale[2];
		float camera_pinhole_offset[2];
		float camera_pos[3];
		float camera_up[3];
		float camera_right[3];
		float camera_fwd[3];
		float camera_near;
		float camera_far;
		float camera_fov;
		float camera_aspect_ratio;
		float motion_vectors_invalid_value;
		uint8_t depth_inverted;
		uint8_t camera_motion_included;
		uint8_t motion_vectors_3d;
		uint8_t reset;
		uint8_t orthographic_projection;
		uint8_t motion_vectors_dilated;
		uint8_t motion_vectors_jittered;
		float min_relative_linear_depth_object_separation;
	};

	const uint32_t FEATURE_DLSS = 0, FEATURE_DLSS_RR = 1001;
	const uint32_t BUFFER_DEPTH = 0, BUFFER_HUDLESS = 2, BUFFER_UI = 23;
	const uint32_t VALID_UNTIL_PRESENT = 1;
	const uint32_t FEATURE_DLSS_G = 1000;
	const uint32_t MARKER_SIMULATION_START = 0, MARKER_PRESENT_START = 4;
}

static_assert(sizeof(sl::BaseStructure) == 32, "sl::BaseStructure");
static_assert(offsetof(sl::Constants, camera_pos) == 32 + 5 * 64 + 24, "sl::Constants");
static_assert(offsetof(sl::Constants, depth_inverted) == 32 + 5 * 64 + 24 + 48 + 20, "sl::Constants");
static_assert(offsetof(sl::ResourceTag, type) == 40, "sl::ResourceTag");
static_assert(offsetof(sl::Resource, state) == 64, "sl::Resource");

// --- Time, log, trace ---------------------------------------------------------

static HMODULE g_module = nullptr;
static LARGE_INTEGER g_frequency, g_started;
static CRITICAL_SECTION g_trace_lock;
static FILE *g_trace = nullptr;

static uint64_t now_us()
{
	LARGE_INTEGER now;
	QueryPerformanceCounter(&now);
	return static_cast<uint64_t>((now.QuadPart - g_started.QuadPart) * 1000000 / g_frequency.QuadPart);
}

static void say(const char *format, ...)
{
	char text[1400];
	va_list args;
	va_start(args, format);
	_vsnprintf_s(text, sizeof(text), _TRUNCATE, format, args);
	va_end(args);
	reshade::log::message(reshade::log::level::info, text);
}

void logf(const char *format, ...)
{
	char text[1024];
	va_list args;
	va_start(args, format);
	_vsnprintf_s(text, sizeof(text), _TRUNCATE, format, args);
	va_end(args);
	reshade::log::message(reshade::log::level::info, text);
}

// A line of the trace (only written when a file framewarp-trace.on lies
// next to the add-on): microseconds, then what the event says.
static void row(const char *format, ...)
{
	if (g_trace == nullptr)
		return;
	char line[768];
	int head = _snprintf_s(line, sizeof(line), _TRUNCATE, "%llu,", now_us());
	va_list args;
	va_start(args, format);
	int body = _vsnprintf_s(line + head, sizeof(line) - head - 2, _TRUNCATE, format, args);
	va_end(args);
	if (body < 0)
		body = static_cast<int>(strlen(line + head));
	line[head + body] = '\n';
	EnterCriticalSection(&g_trace_lock);
	fwrite(line, 1, head + body + 1, g_trace);
	LeaveCriticalSection(&g_trace_lock);
}

static std::wstring beside(const wchar_t *name)
{
	wchar_t path[MAX_PATH] = L"";
	GetModuleFileNameW(g_module, path, MAX_PATH);
	wchar_t *slash = wcsrchr(path, L'\\');
	if (slash != nullptr)
		slash[name[0] != 0 ? 1 : 0] = 0;
	return std::wstring(path) + name;
}

// --- The mouse, as the game reads it ----------------------------------------

static std::atomic<int64_t> g_mouse_x{0}, g_mouse_y{0};

// --- The mouse, as it arrives -------------------------------------------------
//
// With Reflex on, the game reads the mouse once a frame, right before it
// simulates: between then and the present it has read nothing new, though
// the reports are waiting in its queue. (A reader in another process does not
// do: Windows hands a background reader the mouse late and in lumps.)
//
// So the mouse's raw input is made to arrive at a window of the add-on's, on
// a thread of its own, which has each report the moment it comes. Each report
// is kept, and passed on to the game's window as the message the game would
// have had, with a made-up handle in place of the system's; when the game
// asks for that handle's data (GetRawInputData), it is given the kept report.
// The game reads the same reports in the same order as before, and the add-on
// knows exactly which of them the game has read.

struct Arrived
{
	RAWINPUTHEADER header;
	RAWMOUSE mouse;
	// The counts of every report up to and including this one.
	int64_t sum_x, sum_y;
	// When it came.
	uint64_t us;
};
static const uint64_t ARRIVED = 16384;
static Arrived g_arrived[ARRIVED];
// Input delay (the add-on's own, from the menu): the warp is aimed where the mouse pointed this many milliseconds
// ago and not where it points now. A smaller warp for a later turn. 0: off.
static std::atomic<int> g_input_delay_ms{0};
static const int INPUT_DELAY_MOST = 50;
// The newest report (they are numbered from 1), and the newest the game has read (or will never be given).
static std::atomic<uint64_t> g_arrived_count{0}, g_game_took{0};

// --- A record of the mouse and the frames (the menu's Advanced part) ---------
// Nothing is changed by it. Every mouse report, every camera the game hands over and every warp is written to
// framewarp-record.csv beside the game, for three minutes at most: ways of guessing where the mouse will point
// are then tried on it afterwards, away from the game.
//   M, report, when it came (us), the counts so far (x, y)
//   C, when (us), which hand-over, the game's heading, pitch, drawn ahead by (heading, pitch), a frame's time to the
//      screen (us), the time since the hand-over before (us), the newest report, the newest the game had read,
//      the share drawn ahead, whether a frame could be drawn ahead here
//   W, when (us), frame, which hand-over, the newest report the game had read for it, the newest report, radians a
//      count (x, y), drawn ahead by (x, y), turned by (x, y), which picture of how many, made by frame generation,
//      frozen, the mouse known
//   A, when the card got to the warp (us), which hand-over, the report it was aimed by, turned by (x, y), an extra frame
static std::atomic<bool> g_rec{false};
static std::mutex g_rec_lock;
static std::string g_rec_text;
static FILE *g_rec_file = nullptr;
static uint64_t g_rec_mouse = 0;
static std::atomic<uint64_t> g_rec_began_us{0};
static const uint64_t REC_MOST_US = 180000000;

static void rec(const char *format, ...)
{
	if (!g_rec.load(std::memory_order_relaxed))
		return;
	char line[320];
	va_list args;
	va_start(args, format);
	const int length = vsnprintf(line, sizeof(line), format, args);
	va_end(args);
	if (length <= 0 || length >= static_cast<int>(sizeof(line)))
		return;
	std::lock_guard<std::mutex> hold(g_rec_lock);
	g_rec_text.append(line, static_cast<size_t>(length));
}
// (The thread that presents, once a present.)
static void rec_flush()
{
	const bool want = g_rec.load(std::memory_order_relaxed);
	if (!want && g_rec_file == nullptr)
		return;
	const uint64_t now = now_us();
	if (g_rec_file == nullptr)
	{
		g_rec_file = _wfsopen(beside(L"framewarp-record.csv").c_str(), L"wb", _SH_DENYWR);
		if (g_rec_file == nullptr)
		{
			g_rec.store(false);
			say("Frame Warp: framewarp-record.csv could not be written; nothing is recorded");
			return;
		}
		setvbuf(g_rec_file, nullptr, _IOFBF, 1 << 20);
		g_rec_mouse = g_arrived_count.load(std::memory_order_acquire);
		g_rec_began_us.store(now);
		{
			std::lock_guard<std::mutex> hold(g_rec_lock);
			g_rec_text.clear();
		}
		say("Frame Warp: recording the mouse and the frames (framewarp-record.csv, three minutes at most)");
	}
	const uint64_t newest = g_arrived_count.load(std::memory_order_acquire);
	if (newest - g_rec_mouse > ARRIVED - 2)
		g_rec_mouse = newest - (ARRIVED - 2);
	while (g_rec_mouse < newest)
	{
		const Arrived &one = g_arrived[++g_rec_mouse % ARRIVED];
		fprintf(g_rec_file, "M,%llu,%llu,%lld,%lld\n", g_rec_mouse, one.us, one.sum_x, one.sum_y);
	}
	std::string text;
	{
		std::lock_guard<std::mutex> hold(g_rec_lock);
		text.swap(g_rec_text);
	}
	fwrite(text.data(), 1, text.size(), g_rec_file);
	if (!want || now - g_rec_began_us.load() > REC_MOST_US)
	{
		g_rec.store(false);
		fclose(g_rec_file);
		g_rec_file = nullptr;
		g_rec_began_us.store(0);
		say("Frame Warp: the recording is done (framewarp-record.csv)");
	}
}
// When the newest report came.
static std::atomic<uint64_t> g_last_report_us{0};
static std::atomic<bool> g_taken{false};
static HWND g_mouse_window = nullptr;
// Where the game asked for the mouse's input (null: the window with the focus), and how.
static std::atomic<HWND> g_game_mouse_window{nullptr}, g_game_window{nullptr};
static std::atomic<DWORD> g_game_mouse_flags{0};
static std::atomic<uint64_t> g_passed_on{0}, g_kept_back{0};
static const uintptr_t MADE_UP = 0x4657000000000000ull, MADE_UP_MASK = 0xFFFF000000000000ull;

using RegisterRawInputDevicesFn = BOOL WINAPI(PCRAWINPUTDEVICE, UINT, UINT);
static RegisterRawInputDevicesFn *g_register_raw_input_devices = nullptr;

static void took(uint64_t report)
{
	uint64_t before = g_game_took.load(std::memory_order_relaxed);
	while (before < report && !g_game_took.compare_exchange_weak(before, report))
	{
	}
}

static LRESULT CALLBACK mouse_proc(HWND window, UINT message, WPARAM wparam, LPARAM lparam)
{
	if (message == WM_INPUT)
	{
		struct
		{
			RAWINPUTHEADER header;
			RAWMOUSE mouse;
			BYTE more[128];
		} raw;
		UINT size = sizeof(raw);
		if (GetRawInputData(reinterpret_cast<HRAWINPUT>(lparam), RID_INPUT, &raw, &size, sizeof(RAWINPUTHEADER)) != static_cast<UINT>(-1) &&
			raw.header.dwType == RIM_TYPEMOUSE)
		{
			// On to the game, as it would have had it: while the game has the focus (or always, if it asked for that).
			HWND to = g_game_mouse_window.load(std::memory_order_relaxed);
			if (to == nullptr)
				to = g_game_window.load(std::memory_order_relaxed);
			bool ours = (g_game_mouse_flags.load(std::memory_order_relaxed) & RIDEV_INPUTSINK) != 0;
			bool front = false;
			if (const HWND focus = GetForegroundWindow())
			{
				DWORD process = 0;
				GetWindowThreadProcessId(focus, &process);
				front = process == GetCurrentProcessId();
			}
			// (A report the game is not to have, the mouse being another window's, does not turn its picture either.)
			const bool passed = to != nullptr && (front || ours);
			const uint64_t report = g_arrived_count.load(std::memory_order_relaxed) + 1;
			const Arrived &last = g_arrived[(report - 1) % ARRIVED];
			Arrived &one = g_arrived[report % ARRIVED];
			const bool relative = passed && (raw.mouse.usFlags & MOUSE_MOVE_ABSOLUTE) == 0;
			const int64_t sum_x = last.sum_x + (relative ? raw.mouse.lLastX : 0), sum_y = last.sum_y + (relative ? raw.mouse.lLastY : 0);
			one.header = raw.header;
			one.mouse = raw.mouse;
			one.sum_x = sum_x;
			one.sum_y = sum_y;
			one.us = now_us();
			g_arrived_count.store(report, std::memory_order_release);
			if (passed)
				g_last_report_us.store(now_us(), std::memory_order_relaxed);

			if (passed && PostMessageW(to, WM_INPUT, front ? RIM_INPUT : RIM_INPUTSINK, static_cast<LPARAM>(MADE_UP | report)))
				g_passed_on++;
			else
			{
				// (Never to be read by the game: not news to it either.)
				took(report);
				g_kept_back++;
			}
		}
	}
	return DefWindowProcW(window, message, wparam, lparam);
}

static DWORD WINAPI mouse_thread(void *ready)
{
	SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
	WNDCLASSW cls = {};
	cls.lpfnWndProc = mouse_proc;
	cls.hInstance = g_module;
	cls.lpszClassName = L"FrameWarpMouse";
	RegisterClassW(&cls);
	g_mouse_window = CreateWindowExW(0, cls.lpszClassName, L"", 0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, g_module, nullptr);
	SetEvent(static_cast<HANDLE>(ready));
	if (g_mouse_window == nullptr)
		return 1;
	MSG message;
	while (GetMessageW(&message, nullptr, 0, 0) > 0)
		DispatchMessageW(&message);
	return 0;
}

// The registration the game made (or is making) for the mouse, with our
// window in place of its own. Not for a registration that is not plainly the mouse's.
static bool ours_instead(RAWINPUTDEVICE &device)
{
	const DWORD kind = device.dwFlags & 0x30;
	if (g_mouse_window == nullptr || device.usUsagePage != 1 || device.usUsage != 2 || (device.dwFlags & RIDEV_REMOVE) != 0 || kind == RIDEV_EXCLUDE ||
		kind == RIDEV_PAGEONLY)
		return false;
	g_game_mouse_flags.store(device.dwFlags);
	g_game_mouse_window.store(device.hwndTarget);
	device.dwFlags |= RIDEV_INPUTSINK;
	device.hwndTarget = g_mouse_window;
	return true;
}

static BOOL WINAPI on_register_raw_input_devices(PCRAWINPUTDEVICE devices, UINT count, UINT size)
{
	if (devices == nullptr || size != sizeof(RAWINPUTDEVICE) || count == 0 || count > 64)
		return g_register_raw_input_devices(devices, count, size);
	RAWINPUTDEVICE mine[64];
	memcpy(mine, devices, count * sizeof(RAWINPUTDEVICE));
	bool taking = false, leaving = false;
	for (UINT i = 0; i < count; i++)
	{
		if (mine[i].usUsagePage == 1 && mine[i].usUsage == 2 && (mine[i].dwFlags & RIDEV_REMOVE) != 0)
			leaving = true;
		else if (ours_instead(mine[i]))
			taking = true;
	}
	const BOOL done = g_register_raw_input_devices(mine, count, size);
	if (done && (taking || leaving))
	{
		g_taken.store(taking);
		say("Frame Warp: the game %s the mouse's raw input (flags 0x%lX)%s", taking ? "registered for" : "let go of", g_game_mouse_flags.load(),
			taking ? "; it arrives at the add-on first" : "");
	}
	return done;
}

// Once: the window, and the mouse if the game has registered for it already.
static void start_mouse()
{
	static bool started = false;
	if (started)
		return;
	started = true;
	const HANDLE ready = CreateEventW(nullptr, TRUE, FALSE, nullptr);
	const HANDLE thread = ready != nullptr ? CreateThread(nullptr, 0, mouse_thread, ready, 0, nullptr) : nullptr;
	if (thread == nullptr || WaitForSingleObject(ready, 2000) != WAIT_OBJECT_0 || g_mouse_window == nullptr)
	{
		say("Frame Warp: no window for the mouse; it is taken as the game reads it");
		return;
	}
	CloseHandle(thread);
	UINT count = 0;
	GetRegisteredRawInputDevices(nullptr, &count, sizeof(RAWINPUTDEVICE));
	RAWINPUTDEVICE devices[64];
	if (count == 0 || count > 64 || GetRegisteredRawInputDevices(devices, &count, sizeof(RAWINPUTDEVICE)) == static_cast<UINT>(-1))
	{
		say("Frame Warp: the game has not registered for raw input yet; the mouse is taken over when it does");
		return;
	}
	for (UINT i = 0; i < count; i++)
	{
		const DWORD flags = devices[i].dwFlags;
		if (!ours_instead(devices[i]))
			continue;
		if (RegisterRawInputDevices(&devices[i], 1, sizeof(RAWINPUTDEVICE)))
		{
			g_taken.store(true);
			say("Frame Warp: the game had registered for the mouse's raw input (flags 0x%lX); it arrives at the add-on first now", flags);
		}
		else
			say("Frame Warp: the mouse's raw input could not be taken over (error %lu); it is taken as the game reads it", GetLastError());
		return;
	}
	say("Frame Warp: the game has not registered for the mouse's raw input yet; it is taken over when it does");
}

// --- What is known of each frame ---------------------------------------------

struct Vec3
{
	double x, y, z;
};

static Vec3 vec(const float *v)
{
	return {v[0], v[1], v[2]};
}
static double dot(const Vec3 &a, const Vec3 &b)
{
	return a.x * b.x + a.y * b.y + a.z * b.z;
}

// A camera's three directions in the world (the world's Z is up).
struct Axes
{
	Vec3 right, up, fwd;
};

// `part` of the way from camera `a` to camera `b`, which are not far apart.
static Axes partway(const Axes &a, const Axes &b, double part)
{
	const double rest = 1.0 - part;
	const auto unit = [](const Vec3 &v) {
		const double length = std::sqrt(v.x * v.x + v.y * v.y + v.z * v.z);
		return Vec3{v.x / length, v.y / length, v.z / length};
	};
	const auto less = [](const Vec3 &v, const Vec3 &along) {
		const double by = v.x * along.x + v.y * along.y + v.z * along.z;
		return Vec3{v.x - along.x * by, v.y - along.y * by, v.z - along.z * by};
	};
	Axes mid;
	const auto mix = [&](const Vec3 &u, const Vec3 &v) { return Vec3{u.x * rest + v.x * part, u.y * rest + v.y * part, u.z * rest + v.z * part}; };
	mid.fwd = unit(mix(a.fwd, b.fwd));
	mid.right = unit(less(mix(a.right, b.right), mid.fwd));
	mid.up = unit(less(less(mix(a.up, b.up), mid.fwd), mid.right));
	return mid;
}

// The camera turned by `heading` about the world's up and then by `pitch`
// about its own right (radians; the heading is atan2(fwd.y, fwd.x), the
// pitch asin(fwd.z)).
static Axes turned(const Axes &a, double heading, double pitch)
{
	const double c = std::cos(heading), s = std::sin(heading);
	const auto about_up = [&](const Vec3 &v) { return Vec3{v.x * c - v.y * s, v.x * s + v.y * c, v.z}; };
	const Vec3 right = about_up(a.right), up = about_up(a.up), fwd = about_up(a.fwd);
	const double cp = std::cos(pitch), sp = std::sin(pitch);
	return {right, {up.x * cp - fwd.x * sp, up.y * cp - fwd.y * sp, up.z * cp - fwd.z * sp},
		{fwd.x * cp + up.x * sp, fwd.y * cp + up.y * sp, fwd.z * cp + up.z * sp}};
}

static double heading_of(const Vec3 &fwd)
{
	return std::atan2(fwd.y, fwd.x);
}
static double pitch_of(const Vec3 &fwd)
{
	return std::asin(std::clamp(fwd.z, -1.0, 1.0));
}
static double wrapped(double angle)
{
	const double pi = 3.14159265358979323846;
	while (angle > pi)
		angle -= 2 * pi;
	while (angle < -pi)
		angle += 2 * pi;
	return angle;
}
static double between(const Vec3 &a, const Vec3 &b)
{
	return std::acos(std::clamp(dot(a, b), -1.0, 1.0));
}

// World to view for a camera at the origin (the warp turns, it does not
// move, so both cameras are put there): rows are the world's axes, columns
// the camera's right, up and forward.
static void world_to_view(const Axes &a, float out[16])
{
	const float m[16] = {
		static_cast<float>(a.right.x), static_cast<float>(a.up.x), static_cast<float>(a.fwd.x), 0,
		static_cast<float>(a.right.y), static_cast<float>(a.up.y), static_cast<float>(a.fwd.y), 0,
		static_cast<float>(a.right.z), static_cast<float>(a.up.z), static_cast<float>(a.fwd.z), 0,
		0, 0, 0, 1};
	memcpy(out, m, sizeof(m));
}

// The same for a camera that stands `at` from where the world is counted from.
static void world_to_view_at(const Axes &a, const double at[3], float out[16])
{
	world_to_view(a, out);
	out[12] = static_cast<float>(-(at[0] * a.right.x + at[1] * a.right.y + at[2] * a.right.z));
	out[13] = static_cast<float>(-(at[0] * a.up.x + at[1] * a.up.y + at[2] * a.up.z));
	out[14] = static_cast<float>(-(at[0] * a.fwd.x + at[1] * a.fwd.y + at[2] * a.fwd.z));
}

// From one place to another, if that is a step: not nothing (a tenth of a millimetre) and not a jump (a metre).
static bool stepped(const double from[3], const double to[3], double out[3])
{
	const double step[3] = {to[0] - from[0], to[1] - from[1], to[2] - from[2]};
	const double far_off = std::sqrt(step[0] * step[0] + step[1] * step[1] + step[2] * step[2]);
	const bool is = far_off > 1e-4 && far_off < 1.0;
	for (int i = 0; i < 3; i++)
		out[i] = is ? step[i] : 0.0;
	return is;
}

// A check of the camera's place and of the matrices built from it: the game
// tells Streamline, with each frame, the matrix from this frame's picture to
// the one before. The same matrix is built here from the two cameras, and the
// two are compared by where they put points of the picture (in pixels of a
// picture 2560 wide), with the camera's place and without it.
struct Placed
{
	uint64_t count = 0;
	double off_sum = 0, off_most = 0, without_sum = 0, step_sum = 0;
};
static Placed g_placed;
// The camera's place goes into the warp only while that check holds: a score
// that a frame in agreement raises by one and one out of it lowers by four
// (0 to 60; in the warp from 30).
static std::atomic<int> g_place_score{0};
static const int PLACE_ON = 30, PLACE_MOST = 60;
struct Frame
{
	uint32_t index = 0xFFFFFFFFu;
	bool has_camera = false, has_mouse = false;
	Axes axes = {};
	float view_to_clip[16] = {};
	float fov = 0;
	bool depth_inverted = false;
	// Where the camera stands in the game's world.
	double pos[3] = {};
	bool has_pos = false;
	// The mouse's sums and the time when the game began to simulate the frame.
	int64_t mouse[2] = {};
	uint64_t simulated_us = 0;
	// The newest mouse report the game had read by then (if the mouse arrives at the add-on first).
	uint64_t game_took = 0;
	bool taken = false;
	// Which of our copies holds its depth, and the part of it that counts.
	int depth = -1;
	uint32_t depth_size[2] = {};
	// How far ahead of the game's own camera the frame was drawn (heading and pitch, radians; see "Drawing ahead").
	double lead[2] = {};
	bool has_lead = false;
	// Which of the cameras handed over it was drawn with (counted from 1; 0: not known), and where that one stands.
	uint64_t handed = 0;
	double handed_pos[3] = {};
};

// Everything below is under this lock: the game's threads write, the thread
// that presents reads.
static CRITICAL_SECTION g_lock;
static Frame g_frames[64];

static Frame &frame_for(uint32_t index)
{
	Frame &frame = g_frames[index & 63];
	if (frame.index != index)
	{
		frame = Frame{};
		frame.index = index;
	}
	return frame;
}

// --- How far a mouse count turns the camera, measured ------------------------

// One axis (0: the heading from the mouse's x, 1: the pitch from its y).
struct Axis
{
	// Radians a count, once enough frames agree on it.
	double per_count = 0;
	bool known = false;
	// What the last frames the mouse moved in gave, each on its own.
	double window[15] = {};
	int count = 0, next = 0;
	// Raised by a frame the measure foretold, cut by one it did not; the
	// axis is warped while it is high.
	int trust = 0;
};
static Axis g_axis[2];
static const int TRUST_MOST = 24, TRUST_ON = 12, TRUST_CUT = 6;

struct Checks
{
	uint64_t told = 0, missed = 0;
	double off_sum = 0, off_most = 0;
};
static Checks g_checks[2];

// How far the camera built from the measures (as the warp builds its own)
// was from the game's next camera.
struct Built
{
	uint64_t count = 0;
	double off_sum = 0, off_most = 0;
};
static Built g_built;

// The camera turned by `angle` while the game was handed `counts` of the mouse.
static void measured(int which, double counts, double angle)
{
	Axis &axis = g_axis[which];
	if (counts == 0)
	{
		// Turned by something else (a scene, a pad, a vehicle): not the mouse's to foretell.
		if (std::fabs(angle) > 0.01)
			axis.trust = std::max(0, axis.trust - TRUST_CUT);
		return;
	}
	if (axis.known)
	{
		const double told = axis.per_count * counts, off = std::fabs(angle - told);
		const bool right = off <= 1.5 * std::fabs(axis.per_count) + 0.1 * std::fabs(told);
		axis.trust = right ? std::min(TRUST_MOST, axis.trust + 1) : std::max(0, axis.trust - TRUST_CUT);
		Checks &checks = g_checks[which];
		checks.told++;
		checks.missed += right ? 0 : 1;
		checks.off_sum += off;
		checks.off_most = std::max(checks.off_most, off);
	}
	if (std::fabs(counts) < 6 || std::fabs(counts) > 4000)
		return;
	axis.window[axis.next] = angle / counts;
	axis.next = (axis.next + 1) % 15;
	axis.count = std::min(15, axis.count + 1);
	if (axis.count < 8)
		return;
	double sorted[15];
	std::copy(axis.window, axis.window + axis.count, sorted);
	std::sort(sorted, sorted + axis.count);
	const double middle = sorted[axis.count / 2];
	int agree = 0;
	for (int i = 0; i < axis.count; i++)
		agree += std::fabs(sorted[i] - middle) <= 0.15 * std::fabs(middle) ? 1 : 0;
	// (A middle of nothing: the mouse is moving something that is not the camera, a menu's pointer.)
	if (std::fabs(middle) > 2e-5 && agree * 10 >= axis.count * 6)
	{
		axis.per_count = middle;
		axis.known = true;
	}
}

// --- The frame's depth, copied ------------------------------------------------

struct DepthTag
{
	ID3D12Resource *texture = nullptr;
	uint32_t state = 0;
	uint32_t size[2] = {};
};
static DepthTag g_depth_tag;

static ID3D12Device *g_device = nullptr;
// The device as the game has it: ReShade's wrapper of the one above (and
// Streamline's of that). ReShade wraps descriptor heaps, and only a command
// list made through its device takes a wrapped heap; NVIDIA's runtime binds
// heaps made through the game's device, so the list it records on must be
// made through that device too.
static ComPtr<ID3D12Device> g_game_device;
static ComPtr<ID3D12Resource> g_depth[3];
static uint64_t g_depth_like[3] = {};
// Textures no longer used, each kept until lists that may name it have run.
static std::vector<std::pair<uint64_t, ComPtr<ID3D12Resource>>> g_retired;
static std::atomic<uint64_t> g_presents{0};

static const D3D12_RESOURCE_STATES REST = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

static D3D12_RESOURCE_BARRIER transition(ID3D12Resource *resource, D3D12_RESOURCE_STATES before, D3D12_RESOURCE_STATES after)
{
	D3D12_RESOURCE_BARRIER barrier = {};
	barrier.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
	barrier.Transition.pResource = resource;
	barrier.Transition.Subresource = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
	barrier.Transition.StateBefore = before;
	barrier.Transition.StateAfter = after;
	return barrier;
}

static ComPtr<ID3D12Resource> texture(DXGI_FORMAT format, uint64_t width, uint32_t height, D3D12_RESOURCE_FLAGS flags)
{
	D3D12_HEAP_PROPERTIES heap = {};
	heap.Type = D3D12_HEAP_TYPE_DEFAULT;
	D3D12_RESOURCE_DESC desc = {};
	desc.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D;
	desc.Width = width;
	desc.Height = height;
	desc.DepthOrArraySize = 1;
	desc.MipLevels = 1;
	desc.Format = format;
	desc.SampleDesc.Count = 1;
	desc.Flags = flags;
	ComPtr<ID3D12Resource> made;
	if (FAILED(g_device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, REST, nullptr, IID_PPV_ARGS(&made))))
		return nullptr;
	return made;
}

static std::atomic<bool> g_on{true}, g_gave_up{false};
// Whether the camera's going through the world (walking) is in the warp, or its turning alone.
static std::atomic<bool> g_move{true};
// A check of the whole path without anyone at the mouse: with a file
// framewarp-selftest.on next to the add-on, the first frames that have a
// camera and a depth are warped by a sixth of a degree, whatever the mouse does.
static int g_selftest = 0;
static std::atomic<uint64_t> g_depth_copies{0};

// On the game's own list, while the depth is as the game tagged it: the
// frame's depth is copied into a texture of ours, since the game draws the
// next frame's over it. (Under the lock.)
static void copy_depth(uint32_t index, ID3D12GraphicsCommandList *list)
{
	const DepthTag tag = g_depth_tag;
	if (tag.texture == nullptr || g_device == nullptr || list == nullptr)
		return;
	const D3D12_RESOURCE_DESC desc = tag.texture->GetDesc();
	if (desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.SampleDesc.Count != 1)
		return;
	// Read as plain numbers where the format allows a copy into one that is.
	DXGI_FORMAT format = desc.Format;
	D3D12_RESOURCE_FLAGS flags = desc.Flags & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
	switch (desc.Format)
	{
	case DXGI_FORMAT_R32_TYPELESS:
	case DXGI_FORMAT_D32_FLOAT:
	case DXGI_FORMAT_R32_FLOAT:
		format = DXGI_FORMAT_R32_FLOAT;
		flags = D3D12_RESOURCE_FLAG_NONE;
		break;
	case DXGI_FORMAT_R16_TYPELESS:
	case DXGI_FORMAT_D16_UNORM:
	case DXGI_FORMAT_R16_UNORM:
		format = DXGI_FORMAT_R16_UNORM;
		flags = D3D12_RESOURCE_FLAG_NONE;
		break;
	default:
		break;
	}
	const int slot = static_cast<int>(index % 3);
	const uint64_t like[3] = {desc.Width, desc.Height, static_cast<uint64_t>(format)};
	if (memcmp(like, g_depth_like, sizeof(like)) != 0)
	{
		for (ComPtr<ID3D12Resource> &old : g_depth)
			if (old != nullptr)
				g_retired.emplace_back(g_presents.load() + 600, std::move(old));
		memcpy(g_depth_like, like, sizeof(like));
		for (Frame &frame : g_frames)
			frame.depth = -1;
	}
	if (g_depth[slot] == nullptr)
	{
		g_depth[slot] = texture(format, desc.Width, desc.Height, flags);
		if (g_depth[slot] == nullptr)
			return;
	}
	ID3D12Resource *ours = g_depth[slot].Get();
	const D3D12_RESOURCE_STATES tagged = static_cast<D3D12_RESOURCE_STATES>(tag.state);
	const bool readable = (tagged & D3D12_RESOURCE_STATE_COPY_SOURCE) != 0;
	D3D12_RESOURCE_BARRIER to[2] = {transition(ours, REST, D3D12_RESOURCE_STATE_COPY_DEST), transition(tag.texture, tagged, D3D12_RESOURCE_STATE_COPY_SOURCE)};
	D3D12_RESOURCE_BARRIER from[2] = {transition(ours, D3D12_RESOURCE_STATE_COPY_DEST, REST), transition(tag.texture, D3D12_RESOURCE_STATE_COPY_SOURCE, tagged)};
	list->ResourceBarrier(readable ? 1 : 2, to);
	D3D12_TEXTURE_COPY_LOCATION source = {}, target = {};
	source.pResource = tag.texture;
	source.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
	target.pResource = ours;
	target.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
	list->CopyTextureRegion(&target, 0, 0, 0, &source, nullptr);
	list->ResourceBarrier(readable ? 1 : 2, from);
	Frame &frame = frame_for(index);
	frame.depth = slot;
	frame.depth_size[0] = tag.size[0] != 0 ? tag.size[0] : static_cast<uint32_t>(desc.Width);
	frame.depth_size[1] = tag.size[1] != 0 ? tag.size[1] : desc.Height;
	g_depth_copies.fetch_add(1, std::memory_order_relaxed);
}

// --- The picture without the HUD, and the HUD ---------------------------------
//
// A game that can do DLSS frame generation hands Streamline, while that is
// switched on, the frame without its HUD and the HUD's own colour and alpha.
// Those are what NVIDIA's Frame Warp takes to leave the HUD where it is. Each
// is copied when the game tags it (on the game's list, if it gives one, or
// at the present if the game says it stays valid until then).

struct Layer
{
	ComPtr<ID3D12Resource> copy;
	// The two copies before this one: the frame on screen may still be warped from its own (see "Frames of the add-on's own").
	ComPtr<ID3D12Resource> spare[2];
	uint64_t like[3] = {};
	// Tagged since the last present, and copied on the game's list already.
	bool fresh = false, copied = false;
	// Not copied yet: the game's own texture, and the state it is in.
	ID3D12Resource *held = nullptr;
	uint32_t held_state = 0;
	// How many times it was tagged and copied.
	uint64_t tagged = 0;
};
static Layer g_hudless, g_ui;
// The picture without the HUD of each of the game's last frames, by the frame's number: as it stood when the game
// said it was about to present that frame. (Under frame generation the pictures of a frame are presented by
// NVIDIA's thread, while the game may have tagged the next frame's already.) (Under the lock.)
struct Scene
{
	uint32_t index = 0xFFFFFFFFu;
	ComPtr<ID3D12Resource> picture;
};
static Scene g_scenes[4];
static std::atomic<uint64_t> g_layer_copies{0};

// A format a copy can be made in and NVIDIA's runtime can read.
static DXGI_FORMAT readable(DXGI_FORMAT format)
{
	switch (format)
	{
	case DXGI_FORMAT_R8G8B8A8_TYPELESS:
		return DXGI_FORMAT_R8G8B8A8_UNORM;
	case DXGI_FORMAT_B8G8R8A8_TYPELESS:
		return DXGI_FORMAT_B8G8R8A8_UNORM;
	case DXGI_FORMAT_R10G10B10A2_TYPELESS:
		return DXGI_FORMAT_R10G10B10A2_UNORM;
	case DXGI_FORMAT_R16G16B16A16_TYPELESS:
		return DXGI_FORMAT_R16G16B16A16_FLOAT;
	default:
		return format;
	}
}

// The game's texture into the layer's copy, on `list`. (Under the lock.)
static bool copy_layer(Layer &layer, ID3D12Resource *from, uint32_t state, ID3D12GraphicsCommandList *list)
{
	if (from == nullptr || g_device == nullptr || list == nullptr)
		return false;
	const D3D12_RESOURCE_DESC desc = from->GetDesc();
	if (desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.SampleDesc.Count != 1)
		return false;
	const DXGI_FORMAT format = readable(desc.Format);
	const uint64_t like[3] = {desc.Width, desc.Height, static_cast<uint64_t>(format)};
	if (memcmp(like, layer.like, sizeof(like)) != 0)
		for (ComPtr<ID3D12Resource> *old : {std::addressof(layer.copy), std::addressof(layer.spare[0]), std::addressof(layer.spare[1])})
			if (*old != nullptr)
				g_retired.emplace_back(g_presents.load() + 600, std::move(*old));
	std::swap(layer.copy, layer.spare[0]);
	std::swap(layer.spare[0], layer.spare[1]);
	if (memcmp(like, layer.like, sizeof(like)) != 0 || layer.copy == nullptr)
	{
		layer.copy = texture(format, desc.Width, desc.Height, D3D12_RESOURCE_FLAG_NONE);
		if (layer.copy == nullptr)
			return false;
		memcpy(layer.like, like, sizeof(like));
	}
	const D3D12_RESOURCE_STATES tagged = static_cast<D3D12_RESOURCE_STATES>(state);
	const bool as_it_is = (tagged & D3D12_RESOURCE_STATE_COPY_SOURCE) != 0;
	D3D12_RESOURCE_BARRIER to[2] = {transition(layer.copy.Get(), REST, D3D12_RESOURCE_STATE_COPY_DEST), transition(from, tagged, D3D12_RESOURCE_STATE_COPY_SOURCE)};
	D3D12_RESOURCE_BARRIER back[2] = {transition(layer.copy.Get(), D3D12_RESOURCE_STATE_COPY_DEST, REST), transition(from, D3D12_RESOURCE_STATE_COPY_SOURCE, tagged)};
	list->ResourceBarrier(as_it_is ? 1 : 2, to);
	D3D12_TEXTURE_COPY_LOCATION source = {}, target = {};
	source.pResource = from;
	source.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
	target.pResource = layer.copy.Get();
	target.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
	list->CopyTextureRegion(&target, 0, 0, 0, &source, nullptr);
	list->ResourceBarrier(as_it_is ? 1 : 2, back);
	g_layer_copies.fetch_add(1, std::memory_order_relaxed);
	return true;
}

// --- The game's calls into Streamline ---------------------------------------

using SetConstants = uint32_t(const sl::Constants &, const sl::FrameToken &, const sl::ViewportHandle &);
using SetTag = uint32_t(const sl::ViewportHandle &, const sl::ResourceTag *, uint32_t, void *);
using EvaluateFeature = uint32_t(uint32_t, const sl::FrameToken &, const sl::BaseStructure **, uint32_t, void *);
using GetFeatureFunction = uint32_t(uint32_t, const char *, void *&);
using SetMarker = uint32_t(uint32_t, const sl::FrameToken &);
using GetRawInputDataFn = UINT WINAPI(HRAWINPUT, UINT, LPVOID, PUINT, UINT);

static SetConstants *g_set_constants = nullptr;
static SetTag *g_set_tag = nullptr;
static EvaluateFeature *g_evaluate_feature = nullptr;
static GetFeatureFunction *g_get_feature_function = nullptr;
static SetMarker *g_reflex_set_marker = nullptr, *g_pcl_set_marker = nullptr;
static GetRawInputDataFn *g_get_raw_input_data = nullptr;

static std::atomic<uint32_t> g_presenting{0xFFFFFFFFu};
static std::atomic<uint64_t> g_cameras{0};

// --- Drawing ahead -----------------------------------------------------------

// NVIDIA's part: a frame drawn with the camera where it is foretold to be,
// by the speed it had (slReflexGetPredictedCameraData: the turn since the
// frame before, made once more), so that the warp has less to make up.
// Ours: where that is put into a game that does not ask for it, how far
// ahead (NVIDIA's goes one frame ahead; here it is a share of the time from
// the camera's hand-over to the card's warp of its frame, as measured, from
// framewarp-ahead.txt: 1 is all of it, 0 none), and what the camera is
// foretold from: the mouse itself and not the camera's turn (see
// on_set_frame_camera).
//
// Cyberpunk 2077 (2.x) hands its camera to the frame it is about to draw in
// one function, once a frame, on its main thread: f(frame, camera) copies the
// camera to frame + 0x330; the turn is a quaternion (x, y, z, w) at + 0x10
// of it, the camera's x being its right, y its forward and z its up. That
// copy is turned; the camera it was copied from is the game's own and is left.
static std::atomic<float> g_ahead_share{0};
static std::atomic<uint64_t> g_game_delay_us{0}, g_able_us{0};
// How long it is from the game handing a camera over to the card running the warp of its frame (microseconds,
// smoothed over the frames; 0: not known yet). What a frame is drawn ahead by.
static std::atomic<uint64_t> g_reach_us{0};
// The mouse's speed, for drawing ahead, is taken over its reports of about this long before its newest.
static const uint64_t AHEAD_WINDOW_US = 5000;
using SetFrameCamera = void *(void *, void *);
static SetFrameCamera *g_set_frame_camera = nullptr;

// Each camera handed over: as it is drawn, and how far that is ahead of the game's own. (Under g_lock.)
struct Handed
{
	Axes drawn = {};
	double lead[2] = {};
	// Where it stands in the game's world.
	double pos[3] = {};
	// When it was handed over.
	uint64_t us = 0;
};
static Handed g_handed[16];
static uint64_t g_handed_count = 0;
// Movement in the warp. NVIDIA's plugin's way: a frame is warped to the camera the game has made for its next frame,
// as it is, with nothing guessed ahead. So here: the camera is put where the newest camera the game has handed over
// stands (a frame or two on from the frame's own). The newest one, which it is (counted from 1), when it came and
// when a camera last stood somewhere else than the one before it. (A lock of its own, taken last.)
struct Next
{
	uint64_t serial = 0, us = 0, stepped_us = 0;
	double pos[3] = {};
};
static Next g_next;
static std::mutex g_next_lock;
// How well the cameras handed over agree with the place Streamline is told for the same frames. (Under g_lock.)
struct Stood
{
	uint64_t found = 0, lost = 0;
	double sum = 0, most = 0;
};
static Stood g_stood;
struct Ahead
{
	uint64_t handed = 0, turned = 0, found = 0, lost = 0;
	double sum = 0, most = 0;
};
static Ahead g_ahead;

static void spun(const double q[4], const double v[3], double out[3])
{
	const double t[3] = {2 * (q[1] * v[2] - q[2] * v[1]), 2 * (q[2] * v[0] - q[0] * v[2]), 2 * (q[0] * v[1] - q[1] * v[0])};
	out[0] = v[0] + q[3] * t[0] + (q[1] * t[2] - q[2] * t[1]);
	out[1] = v[1] + q[3] * t[1] + (q[2] * t[0] - q[0] * t[2]);
	out[2] = v[2] + q[3] * t[2] + (q[0] * t[1] - q[1] * t[0]);
}
static Axes axes_of(const double q[4])
{
	const double x[3] = {1, 0, 0}, y[3] = {0, 1, 0}, z[3] = {0, 0, 1};
	double right[3], fwd[3], up[3];
	spun(q, x, right);
	spun(q, y, fwd);
	spun(q, z, up);
	return {{right[0], right[1], right[2]}, {up[0], up[1], up[2]}, {fwd[0], fwd[1], fwd[2]}};
}
// a * b
static void times(const double a[4], const double b[4], double out[4])
{
	out[0] = a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1];
	out[1] = a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0];
	out[2] = a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3];
	out[3] = a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2];
}

static void *on_set_frame_camera(void *frame, void *camera)
{
	void *const result = g_set_frame_camera(frame, camera);
	float *const stored = reinterpret_cast<float *>(static_cast<uint8_t *>(frame) + 0x340);
	const double q[4] = {stored[0], stored[1], stored[2], stored[3]};
	const double length = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
	if (!(std::fabs(length - 1) < 0.01))
		return result;
	const uint64_t now = now_us();
	const Axes own = axes_of(q);
	const double steepest = 1.4, heading = heading_of(own.fwd), pitch = pitch_of(own.fwd);
	// (Not while it leans or looks straight up or down: the heading and the pitch are not the whole of it then.)
	const bool level = std::fabs(own.right.z) < 0.02 && std::fabs(pitch) < steepest;
	// The game's own camera at the hand-over before (this thread's alone).
	static double last_heading = 0, last_pitch = 0;
	static uint64_t last_us = 0;
	static bool last_level = false;
	const double share = g_ahead_share.load(std::memory_order_relaxed), delay = static_cast<double>(g_reach_us.load(std::memory_order_relaxed));
	const double dt = static_cast<double>(now - last_us);
	double lead[2] = {};
	EnterCriticalSection(&g_lock);
	// Only while the warp is at work and knows where the mouse points: it has to make up for what is done here.
	const bool told = g_axis[0].known && g_axis[1].known && g_axis[0].trust >= TRUST_ON && g_axis[1].trust >= TRUST_ON;
	const uint64_t took = g_game_took.load(std::memory_order_acquire), newest = g_arrived_count.load(std::memory_order_acquire);
	if (share > 0 && level && last_level && told && g_on.load() && !g_gave_up.load() && now - g_able_us.load(std::memory_order_relaxed) < 250000 &&
		delay >= 1000 && delay <= 100000 && newest >= took && newest - took < ARRIVED - 2)
	{
		// Where the mouse will point when the card runs the warp of this frame, as far as can be told now, from the
		// mouse itself. The camera is the game's as of the newest report it has read. Past that there are the reports
		// that have come since, which are known; and the time from now to the warp, in which the mouse is taken to
		// keep the speed it had over the last few milliseconds. (The window and the share that leave the least to
		// warp were found by trying them on a record of play: see rec. Before, the guess was NVIDIA's way, the
		// camera's own turn over the frame before, stretched forward, which left near twice as much.)
		// (With an input delay the warp aims that much earlier: so much less far ahead, or where the mouse pointed
		// that long ago, which is known.)
		const double ahead_us = share * delay - 1000.0 * std::clamp(g_input_delay_ms.load(std::memory_order_relaxed), 0, INPUT_DELAY_MOST), most = 0.35;
		const Arrived &read = g_arrived[took % ARRIVED];
		double counts[2] = {};
		if (ahead_us >= 0)
		{
			// The speed: the counts between the newest report and the one about the window before it, over the time
			// between those two. None once the newest is older than the window, or than one and a half times the gap
			// before it: the mouse has stopped. (By the reports' own times and not a fixed window from now: a mouse
			// that reports every 8 ms has no report or one in 5 ms, and the guess then jumps from frame to frame. On
			// the record thinned to such a mouse this left 37% to the warp where the fixed window left 65%; with a
			// report every millisecond the two are the same.)
			const Arrived &latest = g_arrived[newest % ARRIVED];
			double speed[2] = {};
			if (newest > 0)
			{
				const uint64_t gap = latest.us - std::min(latest.us, g_arrived[(newest - 1) % ARRIVED].us);
				const uint64_t hold = gap < 25000 ? std::max(AHEAD_WINDOW_US, gap + gap / 2) : AHEAD_WINDOW_US;
				if (now <= latest.us || now - latest.us <= hold)
				{
					uint64_t from = newest;
					for (int steps = 0; from > 0 && steps < 2048 && g_arrived[from % ARRIVED].us + (AHEAD_WINDOW_US - 500) > latest.us; steps++)
						from--;
					uint64_t span = latest.us - std::min(latest.us, g_arrived[from % ARRIVED].us);
					// (The first report after a rest: its own counts, over the window.)
					if (from >= newest || span == 0 || span > 4 * AHEAD_WINDOW_US)
					{
						from = newest - 1;
						span = AHEAD_WINDOW_US;
					}
					const Arrived &then = g_arrived[from % ARRIVED];
					speed[0] = static_cast<double>(latest.sum_x - then.sum_x) / static_cast<double>(span);
					speed[1] = static_cast<double>(latest.sum_y - then.sum_y) / static_cast<double>(span);
				}
			}
			counts[0] = static_cast<double>(latest.sum_x - read.sum_x) + speed[0] * ahead_us;
			counts[1] = static_cast<double>(latest.sum_y - read.sum_y) + speed[1] * ahead_us;
		}
		else
		{
			uint64_t report = newest;
			for (int steps = 0; report > took && steps < 8192 && static_cast<double>(g_arrived[report % ARRIVED].us) - ahead_us > static_cast<double>(now); steps++)
				report--;
			counts[0] = static_cast<double>(g_arrived[report % ARRIVED].sum_x - read.sum_x);
			counts[1] = static_cast<double>(g_arrived[report % ARRIVED].sum_y - read.sum_y);
		}
		lead[0] = std::clamp(g_axis[0].per_count * counts[0], -most, most);
		lead[1] = std::clamp(g_axis[1].per_count * counts[1], -most, most);
		lead[1] = std::clamp(pitch + lead[1], -steepest, steepest) - pitch;
		if (std::fabs(lead[0]) < 1e-6 && std::fabs(lead[1]) < 1e-6)
			lead[0] = lead[1] = 0;
	}
	rec("C,%llu,%llu,%.7f,%.7f,%.7f,%.7f,%.0f,%.0f,%llu,%llu,%.2f,%d\n", now, g_handed_count + 1, heading, pitch, lead[0], lead[1], delay, dt, newest, took, share,
		level && last_level && told ? 1 : 0);
	Handed &handed = g_handed[g_handed_count++ % 16];
	handed.drawn = own;
	handed.us = now;
	handed.lead[0] = lead[0];
	handed.lead[1] = lead[1];
	// Where the camera stands: before its turn, three whole numbers of 1/131072 of a metre.
	int32_t whole[3];
	memcpy(whole, static_cast<uint8_t *>(frame) + 0x330, sizeof(whole));
	for (int i = 0; i < 3; i++)
		handed.pos[i] = whole[i] / 131072.0;
	{
		std::lock_guard<std::mutex> hold(g_next_lock);
		double step[3];
		if (g_next.serial != 0 && stepped(g_next.pos, handed.pos, step))
			g_next.stepped_us = now;
		g_next.serial = g_handed_count;
		g_next.us = now;
		memcpy(g_next.pos, handed.pos, sizeof(g_next.pos));
	}
	g_ahead.handed++;
	if (lead[0] != 0 || lead[1] != 0)
	{
		// About the world's up by the heading, about the camera's own right by the pitch (as `turned` does).
		const double about_up[4] = {0, 0, std::sin(lead[0] / 2), std::cos(lead[0] / 2)}, about_right[4] = {std::sin(lead[1] / 2), 0, 0, std::cos(lead[1] / 2)};
		double half[4], whole[4];
		times(about_up, q, half);
		times(half, about_right, whole);
		for (int i = 0; i < 4; i++)
			stored[i] = static_cast<float>(whole[i]);
		const double written[4] = {stored[0], stored[1], stored[2], stored[3]};
		handed.drawn = axes_of(written);
		const double by = between(own.fwd, handed.drawn.fwd);
		g_ahead.turned++;
		g_ahead.sum += by;
		g_ahead.most = std::max(g_ahead.most, by);
	}
	LeaveCriticalSection(&g_lock);
	last_heading = heading;
	last_pitch = pitch;
	last_us = now;
	last_level = level;
	return result;
}

// How far ahead, set from ReShade's menu or the keys: kept in the file, which is read again a few times a second.
static const float AHEAD_MOST = 3.0f;
// How far ahead without a file that says: half of the time to the screen.
static const float AHEAD_DEFAULT = 1.0f;
// Programs that hook every swap chain of the game to draw on it or to record it take the add-on's own layer for one
// of the game's: they make a D3D11-on-12 device for it (D3D11On12CreateDevice, on the layer's thread, in its present)
// and the game then crashes with a breakpoint in dxgi.dll. Seen with RivaTuner Statistics Server (MSI Afterburner's
// overlay) and with OBS's game capture. With one of them in the program there are no extra frames. (Its name, or null.)
static const char *layer_breaker()
{
	if (GetModuleHandleW(L"RTSSHooks64.dll") != nullptr)
		return "RivaTuner (MSI Afterburner's overlay)";
	if (GetModuleHandleW(L"graphics-hook64.dll") != nullptr)
		return "OBS's game capture";
	return nullptr;
}
// (`settled`: not while the menu's slider is still being dragged; the file and the log once it is let go of.)
static void set_ahead(float share, bool settled = true)
{
	char text[16];
	snprintf(text, sizeof(text), "%.2f", std::clamp(share, 0.0f, AHEAD_MOST));
	share = g_set_frame_camera != nullptr ? strtof(text, nullptr) : 0.0f;
	g_ahead_share.store(share);
	if (!settled)
		return;
	if (FILE *file = _wfsopen(beside(L"framewarp-ahead.txt").c_str(), L"wb", _SH_DENYNO))
	{
		fputs(text, file);
		fclose(file);
	}
	static std::atomic<float> said{-1.0f};
	if (said.exchange(share) != share)
		say("Frame Warp: frames are drawn %.2f of their time to the screen ahead (0: not at all)", share);
}

// The game's function is found by its first instructions (once in the whole
// program, or it is left alone), and made to begin with a jump to ours; ours
// calls a copy of those instructions that jumps back into the rest.
static void hook_frame_camera()
{
	static bool tried = false;
	if (tried)
		return;
	tried = true;
	static const uint8_t first[] = {0x40, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x48, 0x8B, 0xD9, 0x48, 0x81, 0xC1, 0x30, 0x03, 0x00, 0x00, 0xE8};
	static const uint8_t after[] = {0x48, 0x8B, 0x93, 0xB8, 0x06, 0x00, 0x00, 0x48, 0x85, 0xD2};
	const size_t whole = sizeof(first) + 4 + sizeof(after), moved = 16;
	const auto base = reinterpret_cast<uint8_t *>(GetModuleHandleW(nullptr));
	const auto dos = reinterpret_cast<const IMAGE_DOS_HEADER *>(base);
	if (dos->e_magic != IMAGE_DOS_SIGNATURE)
		return;
	const auto nt = reinterpret_cast<const IMAGE_NT_HEADERS *>(base + dos->e_lfanew);
	const IMAGE_SECTION_HEADER *section = IMAGE_FIRST_SECTION(nt);
	uint8_t *target = nullptr;
	int found = 0;
	for (unsigned i = 0; i < nt->FileHeader.NumberOfSections; i++, section++)
	{
		if ((section->Characteristics & IMAGE_SCN_MEM_EXECUTE) == 0 || section->Misc.VirtualSize < whole)
			continue;
		uint8_t *const begin = base + section->VirtualAddress, *const end = begin + section->Misc.VirtualSize - whole;
		for (uint8_t *at = begin; at <= end; at++)
		{
			at = static_cast<uint8_t *>(memchr(at, first[0], end - at + 1));
			if (at == nullptr)
				break;
			if (memcmp(at, first, sizeof(first)) == 0 && memcmp(at + sizeof(first) + 4, after, sizeof(after)) == 0)
			{
				target = at;
				found++;
			}
		}
	}
	if (found != 1)
	{
		say("Frame Warp: this game's hand-over of its camera is not known (%d places like Cyberpunk 2077's): no drawing ahead", found);
		return;
	}
	auto *const copy = static_cast<uint8_t *>(VirtualAlloc(nullptr, 64, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE));
	if (copy == nullptr)
		return;
	const uint8_t jump[6] = {0xFF, 0x25, 0, 0, 0, 0};
	const void *const back = target + moved, *const ours = reinterpret_cast<void *>(&on_set_frame_camera);
	memcpy(copy, target, moved);
	memcpy(copy + moved, jump, 6);
	memcpy(copy + moved + 6, &back, 8);
	g_set_frame_camera = reinterpret_cast<SetFrameCamera *>(copy);
	uint8_t begins[16];
	memcpy(begins, jump, 6);
	memcpy(begins + 6, &ours, 8);
	begins[14] = begins[15] = 0x90;
	// The other threads stand still meanwhile, and none of them is inside those instructions.
	static HANDLE threads[1024];
	int count = 0;
	const HANDLE all = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
	if (all != INVALID_HANDLE_VALUE)
	{
		THREADENTRY32 entry = {sizeof(entry)};
		for (BOOL more = Thread32First(all, &entry); more && count < 1024; more = Thread32Next(all, &entry))
			if (entry.th32OwnerProcessID == GetCurrentProcessId() && entry.th32ThreadID != GetCurrentThreadId())
				if (const HANDLE thread = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, FALSE, entry.th32ThreadID))
					threads[count++] = thread;
		CloseHandle(all);
	}
	bool clear = true, written = false;
	for (int i = 0; i < count; i++)
		SuspendThread(threads[i]);
	for (int i = 0; i < count && clear; i++)
	{
		CONTEXT context;
		context.ContextFlags = CONTEXT_CONTROL;
		if (GetThreadContext(threads[i], &context))
			clear = !(context.Rip >= reinterpret_cast<uintptr_t>(target) && context.Rip < reinterpret_cast<uintptr_t>(target) + moved);
	}
	DWORD protection = 0;
	if (clear && VirtualProtect(target, moved, PAGE_EXECUTE_READWRITE, &protection))
	{
		memcpy(target, begins, moved);
		VirtualProtect(target, moved, protection, &protection);
		FlushInstructionCache(GetCurrentProcess(), target, moved);
		written = true;
	}
	for (int i = 0; i < count; i++)
	{
		ResumeThread(threads[i]);
		CloseHandle(threads[i]);
	}
	say("Frame Warp: the game's hand-over of its camera to the frame it draws (Cyberpunk 2077's, at +0x%llX) %s", static_cast<unsigned long long>(target - base),
		written ? "now passes through the add-on: frames can be drawn ahead (framewarp-ahead.txt)" : "could not be changed: no drawing ahead");
}

static uint32_t on_set_constants(const sl::Constants &c, const sl::FrameToken &token, const sl::ViewportHandle &viewport)
{
	const uint32_t index = static_cast<uint32_t>(token);
	bool sound = true;
	for (int i = 0; i < 3; i++)
		sound = sound && std::isfinite(c.camera_right[i]) && std::isfinite(c.camera_up[i]) && std::isfinite(c.camera_fwd[i]);
	const Axes axes = {vec(c.camera_right), vec(c.camera_up), vec(c.camera_fwd)};
	sound = sound && std::fabs(dot(axes.fwd, axes.fwd) - 1) < 0.01 && std::fabs(dot(axes.right, axes.right) - 1) < 0.01 && c.orthographic_projection != 1;
	EnterCriticalSection(&g_lock);
	Frame &frame = frame_for(index);
	frame.has_camera = sound;
	frame.axes = axes;
	memcpy(frame.view_to_clip, c.camera_view_to_clip, sizeof(frame.view_to_clip));
	frame.fov = c.camera_fov;
	frame.depth_inverted = c.depth_inverted == 1;
	frame.has_pos = sound;
	for (int i = 0; i < 3; i++)
	{
		frame.pos[i] = c.camera_pos[i];
		frame.has_pos = frame.has_pos && std::isfinite(c.camera_pos[i]);
	}
	{
		const Frame &last = g_frames[(index - 1) & 63];
		const double step[3] = {last.pos[0] - frame.pos[0], last.pos[1] - frame.pos[1], last.pos[2] - frame.pos[2]};
		const double far_off = std::sqrt(step[0] * step[0] + step[1] * step[1] + step[2] * step[2]);
		if (frame.has_pos && last.index == index - 1 && last.has_camera && last.has_pos && far_off > 0.01 && far_off < 3 && c.camera_view_to_clip[11] == 1)
		{
			const double none[3] = {};
			float here[16], there[16], there_without[16], with[32], without[32];
			world_to_view(axes, here);
			world_to_view_at(last.axes, step, there);
			world_to_view_at(last.axes, none, there_without);
			Latewarp::buildMatrixBuffer(with, here, c.camera_view_to_clip, there, last.view_to_clip);
			Latewarp::buildMatrixBuffer(without, here, c.camera_view_to_clip, there_without, last.view_to_clip);
			double off = 0, off_without = 0;
			for (int n = 0; n < 8; n++)
			{
				// Four points of the picture, 2 and 20 metres away.
				const double z = n < 4 ? 2.0 : 20.0;
				const double point[4] = {(n & 1) ? 0.7 : -0.7, (n & 2) ? 0.7 : -0.7, c.camera_view_to_clip[10] + c.camera_view_to_clip[14] / z, 1.0};
				double put[3][2];
				const float *const by[3] = {c.clip_to_prev_clip, with, without};
				for (int m = 0; m < 3; m++)
				{
					double out[4];
					for (int k = 0; k < 4; k++)
						out[k] = point[0] * by[m][k] + point[1] * by[m][4 + k] + point[2] * by[m][8 + k] + point[3] * by[m][12 + k];
					put[m][0] = out[0] / out[3] * 1280.0;
					put[m][1] = out[1] / out[3] * 1280.0;
				}
				off = std::max(off, std::hypot(put[1][0] - put[0][0], put[1][1] - put[0][1]));
				off_without = std::max(off_without, std::hypot(put[2][0] - put[0][0], put[2][1] - put[0][1]));
			}
			if (std::isfinite(off) && std::isfinite(off_without))
			{
				g_placed.count++;
				g_placed.off_sum += off;
				g_placed.off_most = std::max(g_placed.off_most, off);
				g_placed.without_sum += off_without;
				g_placed.step_sum += far_off;
				// (In agreement: within two pixels and a third of what the camera's place makes.)
				if (off_without > 3.0)
					g_place_score.store(std::clamp(g_place_score.load() + (off < 2.0 + 0.3 * off_without ? 1 : -4), 0, PLACE_MOST));
			}
		}
	}
	// Which hand-over this camera is: how far ahead of the game's own it was drawn.
	frame.has_lead = false;
	frame.lead[0] = frame.lead[1] = 0;
	frame.handed = 0;
	// (Of the cameras that point the same way, the one that stands nearest to where Streamline is told this frame's
	// stands, if that is within 2 millimetres: Streamline's numbers are less fine than the game's own.)
	double nearest = 2e-3;
	for (uint64_t n = 0; sound && n < 16 && n < g_handed_count; n++)
	{
		const Handed &handed = g_handed[(g_handed_count - 1 - n) % 16];
		const auto apart = [](const Vec3 &a, const Vec3 &b) { return std::sqrt((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y) + (a.z - b.z) * (a.z - b.z)); };
		if (apart(handed.drawn.fwd, axes.fwd) < 5e-5 && apart(handed.drawn.right, axes.right) < 5e-5)
		{
			if (!frame.has_lead)
			{
				frame.has_lead = true;
				frame.lead[0] = handed.lead[0];
				frame.lead[1] = handed.lead[1];
			}
			if (!frame.has_pos)
				break;
			const double off = std::sqrt((handed.pos[0] - frame.pos[0]) * (handed.pos[0] - frame.pos[0]) + (handed.pos[1] - frame.pos[1]) * (handed.pos[1] - frame.pos[1]) +
				(handed.pos[2] - frame.pos[2]) * (handed.pos[2] - frame.pos[2]));
			if (off < nearest)
			{
				nearest = off;
				frame.handed = g_handed_count - n;
				memcpy(frame.handed_pos, handed.pos, sizeof(frame.handed_pos));
			}
		}
	}
	if (sound && frame.has_lead && frame.has_pos)
	{
		if (frame.handed != 0)
		{
			g_stood.found++;
			g_stood.sum += nearest;
			g_stood.most = std::max(g_stood.most, nearest);
		}
		else
			g_stood.lost++;
	}
	if (sound && g_handed_count != 0)
		(frame.has_lead ? g_ahead.found : g_ahead.lost)++;
	// What the mouse did between the frame before and this one, against what the camera did.
	const Frame &before = g_frames[(index - 1) & 63];
	if (sound && before.index == index - 1 && before.has_camera && before.has_mouse && frame.has_mouse && before.fov == frame.fov)
	{
		const double counts[2] = {static_cast<double>(frame.mouse[0] - before.mouse[0]), static_cast<double>(frame.mouse[1] - before.mouse[1])};
		// (The game's own cameras: without what the two frames were drawn ahead by.)
		const double led[2] = {frame.lead[0] - before.lead[0], frame.lead[1] - before.lead[1]};
		measured(0, counts[0], wrapped(heading_of(axes.fwd) - heading_of(before.axes.fwd) - led[0]));
		measured(1, counts[1], pitch_of(axes.fwd) - pitch_of(before.axes.fwd) - led[1]);
		if (g_axis[0].known && g_axis[1].known && (counts[0] != 0 || counts[1] != 0))
		{
			const Axes told = turned(before.axes, g_axis[0].per_count * counts[0] + led[0], g_axis[1].per_count * counts[1] + led[1]);
			const double off = std::max(between(told.fwd, axes.fwd), between(told.right, axes.right));
			g_built.count++;
			g_built.off_sum += off;
			g_built.off_most = std::max(g_built.off_most, off);
		}
	}
	LeaveCriticalSection(&g_lock);
	g_cameras.fetch_add(1, std::memory_order_relaxed);
	row("camera,%u,%.7f,%.7f,%.7f,%.5f,%lld,%lld", index, c.camera_fwd[0], c.camera_fwd[1], c.camera_fwd[2], c.camera_fov, g_mouse_x.load(), g_mouse_y.load());
	return g_set_constants(c, token, viewport);
}

static uint32_t on_set_tag(const sl::ViewportHandle &viewport, const sl::ResourceTag *tags, uint32_t count, void *list)
{
	for (uint32_t i = 0; tags != nullptr && i < count; i++)
	{
		const sl::ResourceTag &one = tags[i];
		ID3D12Resource *const native = one.resource != nullptr ? static_cast<ID3D12Resource *>(one.resource->native) : nullptr;
		// What the game tags, for the log: each kind once, and again when it changes how.
		static uint32_t said[64] = {};
		const uint32_t how = 1 + (native != nullptr ? 2 : 0) + (list != nullptr ? 4 : 0) + one.lifecycle * 8;
		if (one.type < 64 && said[one.type] != how)
		{
			said[one.type] = how;
			if (native != nullptr)
			{
				const D3D12_RESOURCE_DESC desc = native->GetDesc();
				say("Frame Warp: the game tags buffer type %u: %llux%u format %u, state 0x%X, part %ux%u, lifecycle %u, %s", one.type, desc.Width, desc.Height,
					static_cast<uint32_t>(desc.Format), one.resource->state, one.extent.width, one.extent.height, one.lifecycle,
					list != nullptr ? "with a command list" : "without a command list");
			}
			else
				say("Frame Warp: the game tags buffer type %u as nothing", one.type);
		}
		if (one.type == sl::BUFFER_HUDLESS || one.type == sl::BUFFER_UI)
		{
			EnterCriticalSection(&g_lock);
			Layer &layer = one.type == sl::BUFFER_HUDLESS ? g_hudless : g_ui;
			layer.fresh = layer.copied = false;
			layer.held = nullptr;
			// (Kept by the game until the present: copied then, when it surely holds the frame. Otherwise now.)
			if (native != nullptr && one.lifecycle != sl::VALID_UNTIL_PRESENT && list != nullptr)
			{
				layer.fresh = layer.copied = copy_layer(layer, native, one.resource->state, static_cast<ID3D12GraphicsCommandList *>(list));
				if (layer.copied)
					layer.tagged++;
			}
			else if (native != nullptr && one.lifecycle == sl::VALID_UNTIL_PRESENT)
			{
				layer.fresh = true;
				layer.held = native;
				layer.held_state = one.resource->state;
			}
			LeaveCriticalSection(&g_lock);
		}
		if (tags[i].type != sl::BUFFER_DEPTH)
			continue;
		DepthTag tag;
		if (tags[i].resource != nullptr && tags[i].resource->native != nullptr)
		{
			tag.texture = static_cast<ID3D12Resource *>(tags[i].resource->native);
			tag.state = tags[i].resource->state;
			tag.size[0] = tags[i].extent.width;
			tag.size[1] = tags[i].extent.height;
		}
		EnterCriticalSection(&g_lock);
		g_depth_tag = tag;
		LeaveCriticalSection(&g_lock);
	}
	return g_set_tag(viewport, tags, count, list);
}

static uint32_t on_evaluate_feature(uint32_t feature, const sl::FrameToken &token, const sl::BaseStructure **inputs, uint32_t count, void *list)
{
	if ((feature == sl::FEATURE_DLSS || feature == sl::FEATURE_DLSS_RR) && list != nullptr && g_on.load() && !g_gave_up.load())
	{
		const uint32_t index = static_cast<uint32_t>(token);
		EnterCriticalSection(&g_lock);
		if (g_game_device == nullptr)
			static_cast<ID3D12GraphicsCommandList *>(list)->GetDevice(IID_PPV_ARGS(&g_game_device));
		if (frame_for(index).depth < 0)
			copy_depth(index, static_cast<ID3D12GraphicsCommandList *>(list));
		LeaveCriticalSection(&g_lock);
	}
	return g_evaluate_feature(feature, token, inputs, count, list);
}

static void marked(uint32_t marker, const sl::FrameToken &token)
{
	const uint32_t index = static_cast<uint32_t>(token);
	if (marker == sl::MARKER_SIMULATION_START)
	{
		const uint64_t now = now_us();
		EnterCriticalSection(&g_lock);
		Frame &frame = frame_for(index);
		frame.mouse[0] = g_mouse_x.load(std::memory_order_relaxed);
		frame.mouse[1] = g_mouse_y.load(std::memory_order_relaxed);
		frame.game_took = g_game_took.load(std::memory_order_acquire);
		frame.taken = g_taken.load(std::memory_order_relaxed);
		frame.simulated_us = now;
		frame.has_mouse = true;
		LeaveCriticalSection(&g_lock);
	}
	else if (marker == sl::MARKER_PRESENT_START)
	{
		g_presenting.store(index, std::memory_order_relaxed);
		static uint64_t counted = 0;
		EnterCriticalSection(&g_lock);
		Scene &scene = g_scenes[index & 3];
		scene.index = index;
		scene.picture = g_hudless.tagged != counted ? g_hudless.copy : nullptr;
		counted = g_hudless.tagged;
		LeaveCriticalSection(&g_lock);
	}
}

static uint32_t on_reflex_set_marker(uint32_t marker, const sl::FrameToken &token)
{
	marked(marker, token);
	return g_reflex_set_marker(marker, token);
}

static uint32_t on_pcl_set_marker(uint32_t marker, const sl::FrameToken &token)
{
	marked(marker, token);
	return g_pcl_set_marker(marker, token);
}

// The game hands over the frame without its HUD only while its DLSS frame
// generation is switched on. Frame generation itself is not wanted (the warp
// is of the frames the game draws): what the game asks for is passed on to
// Streamline as "off", and the game goes on tagging.
using DlssgSetOptions = uint32_t(const sl::ViewportHandle &, const sl::BaseStructure &);
static DlssgSetOptions *g_dlssg_set_options = nullptr;
static std::atomic<uint32_t> g_dlssg_asked{0};
// Frame generation under the warp (the menu's box): NVIDIA's frame generation left to run. 0: not (as above). 3: it
// runs and every picture it shows is warped, the ones it made too. (1 and 2 are tests, set in ReShade.ini only: 1
// warps nothing and counts what reaches the screen, 2 gives every picture of a frame the same aim.) The pictures it
// made of a frame are shown first and the game's own last; a made picture is taken as drawn that share of the way
// from the camera of the frame before to this frame's. It has the HUD in it and no depth of its own: it is turned
// and not moved, and its picture without the HUD is worked out (see APART_SOURCE).
static std::atomic<int> g_fg_test{0};
struct Generated
{
	std::atomic<uint64_t> first{0}, again{0}, gap_sum_us{0}, gap_most_us{0}, warped{0}, warped_real{0}, unhud{0}, unsure{0};
	std::atomic<uint32_t> first_thread{0}, again_thread{0};
};
static Generated g_fg;
// This present: the same frame of the game's as the present before (under frame generation: the game's own picture,
// after the one made for it). And whether the frame before this one was shown twice (frame generation is at work).
static bool g_present_again = false;
// How many pictures the frame before this one was shown as (1: no frame generation at work), and which of this
// frame's pictures this present is (0 the first). The pictures frame generation made come first, the game's own last.
static uint32_t g_fg_size = 1, g_fg_place = 0;
// How many of the game's frames in a row have been shown as the same number of pictures as the one before. Which
// picture of a frame's is the game's own is told by counting (it is the last), from the frame before's count: so it
// is only known while that count holds. Frame generation drops pictures when the card cannot keep up, and the count
// then changes from frame to frame.
static uint32_t g_fg_steady = 0;
// The time from one of the game's frames to the next, as they are presented (microseconds, smoothed). The pictures
// of a frame are presented within a millisecond of each other and the card shows them evenly apart: in experiment 3
// each picture frame generation made is aimed where the mouse pointed as long ago as it is shown before the game's
// own, so that the aims are as far apart as the pictures.
static uint64_t g_fg_frame_us = 0;
static std::atomic<uint32_t> g_fg_sizes[8];
// How many pictures to a frame are asked of frame generation in the experiment (2 to 6; 0: what the game asks), and
// the most frames it says it can make between two of the game's (0: not said yet).
static const int FG_MULT_MOST = 6;
static std::atomic<int> g_fg_mult{0};
static std::atomic<uint32_t> g_fg_most{0};

// How much earlier than now the mouse is read for this present's picture (experiment 3).
static uint64_t fg_earlier_us()
{
	if (g_fg_test.load(std::memory_order_relaxed) != 3 || g_fg_size < 2 || g_fg_place + 1 >= g_fg_size)
		return 0;
	return g_fg_frame_us * (g_fg_size - 1 - g_fg_place) / g_fg_size;
}

// What frame generation says of itself, as the game asks it (sl::DLSSGState: from version 2 on, the most frames it
// can make between two of the game's is its fourth 32-bit number after the 64-bit one).
using DlssgGetState = uint32_t(const sl::ViewportHandle &, sl::BaseStructure &, const sl::BaseStructure *);
static DlssgGetState *g_dlssg_get_state = nullptr;

static uint32_t on_dlssg_get_state(const sl::ViewportHandle &viewport, sl::BaseStructure &state, const sl::BaseStructure *options)
{
	const uint32_t result = g_dlssg_get_state(viewport, state, options);
	if (result == 0 && state.version >= 2)
	{
		const uint32_t most = *reinterpret_cast<const uint32_t *>(reinterpret_cast<const char *>(&state) + sizeof(sl::BaseStructure) + 20);
		if (most < 16 && g_fg_most.exchange(most) != most)
			say("Frame Warp: frame generation says it can make at most %u frames between two of the game's (%ux)", most, most + 1);
	}
	return result;
}

static uint32_t on_dlssg_set_options(const sl::ViewportHandle &viewport, const sl::BaseStructure &options)
{
	// (sl::DLSSGOptions: its mode comes first, 0 off, 1 on, 2 auto.)
	uint32_t *const mode = reinterpret_cast<uint32_t *>(const_cast<char *>(reinterpret_cast<const char *>(&options)) + sizeof(sl::BaseStructure));
	const uint32_t asked = *mode;
	const bool news = g_dlssg_asked.exchange(asked) != asked;
	static std::atomic<int> passed{-1};
	const int test = g_fg_test.load(std::memory_order_relaxed);
	if (test != 0 && asked != 0)
	{
		// (Its count of frames to make between two of the game's comes after the mode.)
		uint32_t *const count = mode + 1;
		const uint32_t own = *count, most = g_fg_most.load();
		const int mult = g_fg_mult.load(std::memory_order_relaxed);
		uint32_t want = mult >= 2 ? static_cast<uint32_t>(mult - 1) : own;
		if (most != 0 && want > most)
			want = most;
		MEMORY_BASIC_INFORMATION where = {};
		if (want != own && (VirtualQuery(count, &where, sizeof(where)) == 0 || (where.Protect & (PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE)) == 0))
			want = own;
		static std::atomic<uint32_t> refused{0};
		if (want == refused.load())
			want = own;
		const int what = test * 100 + static_cast<int>(want);
		if (passed.exchange(what) != what || news)
			say("Frame Warp: experiment %d: the game's DLSS frame generation (mode %u, %u frames between two of its own) is passed on to Streamline "
				"asking for %u (%ux): frames are generated", test, asked, own, want, want + 1);
		if (want == own)
			return g_dlssg_set_options(viewport, options);
		*count = want;
		uint32_t result = g_dlssg_set_options(viewport, options);
		*count = own;
		if (result != 0)
		{
			say("Frame Warp: Streamline refused %u frames between two of the game's (result %u); the game's own %u is asked for instead", want, result, own);
			refused.store(want);
			result = g_dlssg_set_options(viewport, options);
		}
		return result;
	}
	if (passed.exchange(0) > 0)
		say("Frame Warp: the experiment with frame generation is over: passed on to Streamline as off again");
	if (asked == 0)
	{
		if (news)
			say("Frame Warp: the game switched its DLSS frame generation off; it no longer hands over the frame without the HUD");
		return g_dlssg_set_options(viewport, options);
	}
	MEMORY_BASIC_INFORMATION memory = {};
	if (VirtualQuery(mode, &memory, sizeof(memory)) == 0 || (memory.Protect & (PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE)) == 0)
	{
		if (news)
			say("Frame Warp: the game switched its DLSS frame generation on (mode %u) and that could not be passed on as off: frames are generated", asked);
		return g_dlssg_set_options(viewport, options);
	}
	if (news)
		say("Frame Warp: the game switched its DLSS frame generation on (mode %u); passed on to Streamline as off, no frames are generated", asked);
	*mode = 0;
	const uint32_t result = g_dlssg_set_options(viewport, options);
	*mode = asked;
	return result;
}

// What the game asks Streamline about its features, for the log (each answer once, and again when it changes).
using IsFeatureSupported = uint32_t(uint32_t, const void *);
using IsFeatureLoaded = uint32_t(uint32_t, bool &);
using SetFeatureLoaded = uint32_t(uint32_t, bool);
static IsFeatureSupported *g_is_feature_supported = nullptr;
static IsFeatureLoaded *g_is_feature_loaded = nullptr;
static SetFeatureLoaded *g_set_feature_loaded = nullptr;

static bool news_of(uint32_t feature, int what, uint32_t answer)
{
	static std::atomic<uint32_t> last[3][8];
	const uint32_t features[8] = {0, 1, 3, 4, 1000, 1001, 1002, 1003};
	for (int i = 0; i < 8; i++)
		if (features[i] == feature)
			return last[what][i].exchange(answer + 1) != answer + 1;
	return false;
}

static uint32_t on_is_feature_supported(uint32_t feature, const void *adapter)
{
	const uint32_t result = g_is_feature_supported(feature, adapter);
	if (news_of(feature, 0, result))
		say("Frame Warp: the game asked whether feature %u is supported: result %u (0 is yes)", feature, result);
	return result;
}

static uint32_t on_is_feature_loaded(uint32_t feature, bool &loaded)
{
	const uint32_t result = g_is_feature_loaded(feature, loaded);
	if (news_of(feature, 1, result * 2 + (loaded ? 1 : 0)))
		say("Frame Warp: the game asked whether feature %u is loaded: %s (result %u)", feature, loaded ? "yes" : "no", result);
	return result;
}

static uint32_t on_set_feature_loaded(uint32_t feature, bool loaded)
{
	const uint32_t result = g_set_feature_loaded(feature, loaded);
	if (news_of(feature, 2, result * 2 + (loaded ? 1 : 0)))
		say("Frame Warp: the game %s feature %u (result %u)", loaded ? "loaded" : "unloaded", feature, result);
	return result;
}

static uint32_t on_get_feature_function(uint32_t feature, const char *name, void *&function)
{
	const uint32_t result = g_get_feature_function(feature, name, function);
	if (name != nullptr && (feature == sl::FEATURE_DLSS_G || result != 0))
	{
		// (Each of a feature's functions once per answer.)
		static char said[32][48];
		static uint32_t said_result[32];
		static std::atomic<int> count{0};
		bool told = false;
		const int known = count.load();
		for (int i = 0; i < known && !told; i++)
			told = strncmp(said[i], name, 47) == 0 && said_result[i] == result;
		if (!told && known < 32)
		{
			strncpy_s(said[known], name, 47);
			said_result[known] = result;
			count.store(known + 1);
			say("Frame Warp: the game asked for function %s of feature %u: result %u (0 is given, 31 is feature missing)", name, feature, result);
		}
	}
	if (result != 0 || name == nullptr || function == nullptr)
		return result;
	if (feature == sl::FEATURE_DLSS_G && strcmp(name, "slDLSSGGetState") == 0)
	{
		if (function != reinterpret_cast<void *>(&on_dlssg_get_state))
			g_dlssg_get_state = reinterpret_cast<DlssgGetState *>(function);
		function = reinterpret_cast<void *>(&on_dlssg_get_state);
		return result;
	}
	if (feature == sl::FEATURE_DLSS_G && strcmp(name, "slDLSSGSetOptions") == 0)
	{
		if (function != reinterpret_cast<void *>(&on_dlssg_set_options))
			g_dlssg_set_options = reinterpret_cast<DlssgSetOptions *>(function);
		function = reinterpret_cast<void *>(&on_dlssg_set_options);
		return result;
	}
	const struct
	{
		const char *name;
		SetMarker **real;
		SetMarker *ours;
	} wrapped[] = {{"slReflexSetMarker", &g_reflex_set_marker, &on_reflex_set_marker}, {"slPCLSetMarker", &g_pcl_set_marker, &on_pcl_set_marker}};
	for (const auto &one : wrapped)
	{
		if (strcmp(name, one.name) != 0)
			continue;
		if (function != reinterpret_cast<void *>(one.ours))
			*one.real = reinterpret_cast<SetMarker *>(function);
		function = reinterpret_cast<void *>(one.ours);
	}
	return result;
}

static UINT WINAPI on_get_raw_input_data(HRAWINPUT input, UINT command, LPVOID data, PUINT size, UINT header_size)
{
	// A report of ours, passed on to the game under a made-up handle.
	if ((reinterpret_cast<uintptr_t>(input) & MADE_UP_MASK) == MADE_UP)
	{
		const uint64_t report = reinterpret_cast<uintptr_t>(input) & ~MADE_UP_MASK, newest = g_arrived_count.load(std::memory_order_acquire);
		const UINT whole = command == RID_HEADER ? sizeof(RAWINPUTHEADER) : sizeof(RAWINPUTHEADER) + sizeof(RAWMOUSE);
		if (report == 0 || report > newest || newest - report >= ARRIVED - 2 || size == nullptr || header_size != sizeof(RAWINPUTHEADER) ||
			(command != RID_INPUT && command != RID_HEADER))
		{
			SetLastError(ERROR_INVALID_HANDLE);
			return static_cast<UINT>(-1);
		}
		if (data == nullptr)
		{
			*size = whole;
			return 0;
		}
		if (*size < whole)
		{
			*size = whole;
			SetLastError(ERROR_INSUFFICIENT_BUFFER);
			return static_cast<UINT>(-1);
		}
		const Arrived &one = g_arrived[report % ARRIVED];
		memcpy(data, &one, whole);
		if (command == RID_INPUT && report > g_game_took.load(std::memory_order_relaxed))
		{
			if ((one.mouse.usFlags & MOUSE_MOVE_ABSOLUTE) == 0)
			{
				g_mouse_x.fetch_add(one.mouse.lLastX, std::memory_order_relaxed);
				g_mouse_y.fetch_add(one.mouse.lLastY, std::memory_order_relaxed);
			}
			took(report);
		}
		return whole;
	}
	const UINT result = g_get_raw_input_data(input, command, data, size, header_size);
	if (command == RID_INPUT && data != nullptr && result != static_cast<UINT>(-1) && result >= sizeof(RAWINPUTHEADER) + sizeof(RAWMOUSE))
	{
		const RAWINPUT *raw = static_cast<const RAWINPUT *>(data);
		if (raw->header.dwType == RIM_TYPEMOUSE && (raw->data.mouse.usFlags & MOUSE_MOVE_ABSOLUTE) == 0)
		{
			g_mouse_x.fetch_add(raw->data.mouse.lLastX, std::memory_order_relaxed);
			g_mouse_y.fetch_add(raw->data.mouse.lLastY, std::memory_order_relaxed);
		}
	}
	return result;
}

// --- Import table entries ----------------------------------------------------

// Points `module`'s import of `name` from `dll` at `ours` (null: at nothing
// new); what it pointed at before, or null if there is no such import.
static void *redirect(HMODULE module, const char *dll, const char *name, void *ours)
{
	const auto base = reinterpret_cast<uint8_t *>(module);
	const auto dos = reinterpret_cast<const IMAGE_DOS_HEADER *>(base);
	if (dos->e_magic != IMAGE_DOS_SIGNATURE)
		return nullptr;
	const auto nt = reinterpret_cast<const IMAGE_NT_HEADERS *>(base + dos->e_lfanew);
	const IMAGE_DATA_DIRECTORY &directory = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
	if (directory.VirtualAddress == 0)
		return nullptr;
	for (auto imports = reinterpret_cast<const IMAGE_IMPORT_DESCRIPTOR *>(base + directory.VirtualAddress); imports->Name != 0; imports++)
	{
		if (_stricmp(reinterpret_cast<const char *>(base + imports->Name), dll) != 0 || imports->OriginalFirstThunk == 0)
			continue;
		auto names = reinterpret_cast<const IMAGE_THUNK_DATA *>(base + imports->OriginalFirstThunk);
		auto slots = reinterpret_cast<IMAGE_THUNK_DATA *>(base + imports->FirstThunk);
		for (; names->u1.AddressOfData != 0; names++, slots++)
		{
			if (IMAGE_SNAP_BY_ORDINAL(names->u1.Ordinal))
				continue;
			const auto by_name = reinterpret_cast<const IMAGE_IMPORT_BY_NAME *>(base + names->u1.AddressOfData);
			if (strcmp(by_name->Name, name) != 0)
				continue;
			void *before = reinterpret_cast<void *>(slots->u1.Function);
			if (ours == nullptr)
				return before;
			DWORD protection = 0;
			if (!VirtualProtect(&slots->u1.Function, sizeof(void *), PAGE_READWRITE, &protection))
				return nullptr;
			slots->u1.Function = reinterpret_cast<ULONG_PTR>(ours);
			VirtualProtect(&slots->u1.Function, sizeof(void *), protection, &protection);
			return before;
		}
	}
	return nullptr;
}

static bool g_redirected = false;

static void redirect_all()
{
	if (g_redirected)
		return;
	g_redirected = true;
	const HMODULE game = GetModuleHandleW(nullptr);
	const struct
	{
		const char *dll, *name;
		void **real;
		void *ours;
	} imports[] = {
		{"sl.interposer.dll", "slSetConstants", reinterpret_cast<void **>(&g_set_constants), reinterpret_cast<void *>(&on_set_constants)},
		{"sl.interposer.dll", "slSetTag", reinterpret_cast<void **>(&g_set_tag), reinterpret_cast<void *>(&on_set_tag)},
		{"sl.interposer.dll", "slEvaluateFeature", reinterpret_cast<void **>(&g_evaluate_feature), reinterpret_cast<void *>(&on_evaluate_feature)},
		{"sl.interposer.dll", "slGetFeatureFunction", reinterpret_cast<void **>(&g_get_feature_function), reinterpret_cast<void *>(&on_get_feature_function)},
		{"sl.interposer.dll", "slIsFeatureSupported", reinterpret_cast<void **>(&g_is_feature_supported), reinterpret_cast<void *>(&on_is_feature_supported)},
		{"sl.interposer.dll", "slIsFeatureLoaded", reinterpret_cast<void **>(&g_is_feature_loaded), reinterpret_cast<void *>(&on_is_feature_loaded)},
		{"sl.interposer.dll", "slSetFeatureLoaded", reinterpret_cast<void **>(&g_set_feature_loaded), reinterpret_cast<void *>(&on_set_feature_loaded)},
		{"USER32.dll", "GetRawInputData", reinterpret_cast<void **>(&g_get_raw_input_data), reinterpret_cast<void *>(&on_get_raw_input_data)},
		{"USER32.dll", "RegisterRawInputDevices", reinterpret_cast<void **>(&g_register_raw_input_devices),
			reinterpret_cast<void *>(&on_register_raw_input_devices)},
	};
	char found[512] = "", missing[512] = "";
	for (const auto &import : imports)
	{
		// (The real function is known before the entry points at ours: another thread may be calling.)
		void *before = redirect(game, import.dll, import.name, nullptr);
		if (before != nullptr)
		{
			*import.real = before;
			redirect(game, import.dll, import.name, import.ours);
		}
		char *list = before != nullptr ? found : missing;
		strcat_s(list, 512, list[0] != 0 ? ", " : "");
		strcat_s(list, 512, import.name);
	}
	say("Frame Warp: the game's calls now pass through the add-on: %s%s%s", found[0] != 0 ? found : "none",
		missing[0] != 0 ? "; not imported by the game (no warp without them): " : "", missing);
}

// --- The warp, at the present --------------------------------------------------

// One warp's own things: there are four, used in turn.
struct Own
{
	ComPtr<ID3D12CommandAllocator> allocator;
	uint64_t sent = 0;
	// The two cameras as NVIDIA's runtime reads them when the card runs the
	// warp (Latewarp.MatrixBuffer), and what it takes to write them once more
	// at that moment, with the mouse as it is then. (Under g_late_lock.)
	ComPtr<ID3D12Resource> buffer;
	float *map = nullptr;
	Axes axes = {};
	float view_to_clip[16] = {};
	double per_count[2] = {};
	int64_t base[2] = {};
	// The camera the picture was drawn with, if that is not `axes` (a picture frame generation made: see g_fg_test),
	// and how much earlier than now the mouse is read for it.
	Axes rendered = {};
	uint64_t earlier_us = 0, floor_us = 0;
	// The aimed camera's projection (wider than the drawn one's when the view is zoomed out), and whether the
	// picture is a frozen one: its camera may then stand any distance from where it was drawn.
	float clip_aimed[16] = {};
	bool any_distance = false;
	// The report the game drew the frame from.
	uint64_t took = 0;
	bool again = false, again_mouse = false, moving = false;
	uint64_t handed_us = 0, aimed_us = 0;
	// When the game handed over the camera of the frame (0: not known, or not a frame of the game's own).
	uint64_t camera_us = 0;
	// The turn as it was at the present, and when its frame was simulated.
	double turn[2] = {};
	uint64_t simulated_us = 0;
	// Movement in the warp: which camera handed over the frame was drawn with, and where that one stands.
	bool place = false;
	uint64_t handed = 0;
	double pos[3] = {};
	// How far ahead of the game's own camera the frame was drawn.
	double lead[2] = {};
	// One of the add-on's own frames between the game's (not counted with the warps of the game's frames).
	bool extra = false;
	// The three pictures of the pass that works out the HUD's cover, as the card is shown them.
	ComPtr<ID3D12DescriptorHeap> views;
};
static Own g_own[4];
static uint64_t g_warps = 0;
// NVIDIA's own plugin has the card wait, right before the warp, on a fence
// that is signalled once the newest camera is in the buffer. So here: the
// card waits at a gate before each warp, and the thread that watches the
// card writes the buffer again and opens the gate the moment the card gets
// there. A gate that is not opened in a quarter of a second is opened anyway.
static CRITICAL_SECTION g_late_lock;
static ComPtr<ID3D12Fence> g_gate;
static uint64_t g_gates = 0, g_gate_at_us[64] = {};
static std::atomic<uint64_t> g_late_count{0}, g_late_sum_us{0}, g_gates_forced{0};
static ComPtr<ID3D12GraphicsCommandList> g_list;
// The list above as the card's queue takes it: what ReShade's wrapper holds.
static ID3D12CommandList *g_list_inside = nullptr;
static thread_local bool t_making_list = false;
static ComPtr<ID3D12Device> g_list_device;
static ComPtr<ID3D12Fence> g_fence;
static uint64_t g_sent = 0;
static HANDLE g_done = nullptr;

static ComPtr<ID3D12Resource> g_colour, g_output;
static uint64_t g_picture_like[3] = {};
static Latewarp g_warp;
static int g_failures = 0;
static bool g_said_format = false, g_said_first = false;

// Since the last line in the log.
struct Stats
{
	uint64_t warped = 0, still = 0, off = 0, untold = 0, no_camera = 0, no_depth = 0, cut = 0, failed = 0, fresh = 0, fresh_reports = 0, hud = 0;
	uint64_t walked = 0, masked = 0, led = 0;
	double lead_sum = 0;
	double angle_sum = 0, angle_most = 0, age_sum_ms = 0, walk_sum = 0, walk_most = 0;
};
static Stats g_stats;
static uint64_t g_last_line_us = 0, g_last_presents = 0;

// How long after a warp was aimed (the mouse read, the list handed to the
// queue) the card had finished it: a thread waits on the fence for each.
static std::atomic<uint64_t> g_sent_known{0}, g_sent_at_us[64];
// For the counter on screen: of each present, when the game began to simulate
// its frame (0: not known) and whether it was warped. From those and the time
// the card was done: how old the mouse in the picture is when the card has
// finished it, as the game made it and as shown.
static std::atomic<uint64_t> g_sent_simulated_us[64], g_sent_gate[64];
// What each signal on the fence marks: 0 a frame as the game made it, 1 the
// card about to run a warp (it waits at the gate), 2 a warp done. And whose.
static std::atomic<uint8_t> g_sent_kind[64], g_sent_slot[64];
static std::atomic<float> g_osd_game_ms{0}, g_osd_warp_ms{0};
static std::atomic<uint64_t> g_osd_warp_at_us{0};
static std::atomic<bool> g_osd_trusted{false};
// The frame being presented: without its HUD, and the HUD (null: the game did not hand them over).
static ComPtr<ID3D12Resource> g_present_hudless, g_present_ui;
static ID3D12Resource *g_present_held[2] = {};
static uint32_t g_present_held_state[2] = {};
static bool g_said_hud = false, g_said_no_hud = false;
static bool g_signalled = false;

// The HUD's cover, worked out. (This step is the add-on's, not NVIDIA's.)
// NVIDIA's runtime leaves the HUD where it is given three pictures: the frame
// with the HUD, the frame without it, and how much the HUD covers each pixel.
// This game hands over the second only. The third is worked out from the
// other two, per pixel: the least cover a HUD must have to turn the frame
// without it into the frame with it (0 where the two are the same).
static const char COVER_SOURCE[] =
	"Texture2D<float4> shown : register(t0);\n"
	"Texture2D<float4> scene : register(t1);\n"
	"RWTexture2D<float4> cover : register(u0);\n"
	"[numthreads(8, 8, 1)]\n"
	"void main(uint3 id : SV_DispatchThreadID)\n"
	"{\n"
	"	float3 b = saturate(shown[id.xy].rgb), h = saturate(scene[id.xy].rgb);\n"
	"	float3 lit = (b - h) / max(1.0 - h, 1.0 / 255.0);\n"
	"	float3 dimmed = (h - b) / max(h, 1.0 / 255.0);\n"
	"	float3 each = max(lit, dimmed);\n"
	"	float3 apart = abs(b - h);\n"
	"	float gap = max(apart.r, max(apart.g, apart.b));\n"
	"	float a = saturate(max(each.r, max(each.g, each.b))) * smoothstep(1.5 / 255.0, 4.0 / 255.0, gap);\n"
	"	cover[id.xy] = float4(0.0, 0.0, 0.0, a);\n"
	"}\n";
// What the camera holds: the gun and the arms. (Filling the mask is the
// add-on's; the mask is NVIDIA's: Latewarp.NoWarpMask, a pixel marked in it
// is left where it is.) The game hands over no such mask. What the camera
// holds is drawn nearer than the rest of the world, so the mask is filled
// from the frame's depth: everything nearer than a distance that is set per
// game, in metres, in framewarp-gun.txt next to the add-on (none: no mask).
static const char MASK_SOURCE[] =
	"Texture2D<float> depth : register(t0);\n"
	"RWTexture2D<float> mask : register(u0);\n"
	"cbuffer how : register(b0) { float nearest; float inverted; };\n"
	"[numthreads(8, 8, 1)]\n"
	"void main(uint3 id : SV_DispatchThreadID)\n"
	"{\n"
	"	float d = depth[id.xy];\n"
	"	bool held = inverted > 0.5 ? d > nearest : d < nearest;\n"
	"	mask[id.xy] = held ? 1.0 : 0.0;\n"
	"}\n";
// The HUD on a picture frame generation made. (These two steps are the add-on's, not NVIDIA's.) Such a picture has
// the HUD in it and the game hands over none without. What the HUD added to the game's last frame (that frame with
// the HUD less that frame without it) is kept, and taken off the made picture: that is its picture without the HUD,
// as near as it can be had. NVIDIA's runtime is then given the same three pictures as for a frame of the game's.
static const char APART_SOURCE[] =
	"Texture2D<float4> shown : register(t0);\n"
	"Texture2D<float4> scene : register(t1);\n"
	"RWTexture2D<float4> apart : register(u0);\n"
	"[numthreads(8, 8, 1)]\n"
	"void main(uint3 id : SV_DispatchThreadID)\n"
	"{\n"
	"	float3 d = shown[id.xy].rgb - scene[id.xy].rgb;\n"
	"	float gap = max(abs(d.r), max(abs(d.g), abs(d.b)));\n"
	"	apart[id.xy] = float4(d * smoothstep(1.5 / 255.0, 4.0 / 255.0, gap), 1.0);\n"
	"}\n";
static const char UNHUD_SOURCE[] =
	"Texture2D<float4> made : register(t0);\n"
	"Texture2D<float4> apart : register(t1);\n"
	"RWTexture2D<float4> scene : register(u0);\n"
	"[numthreads(8, 8, 1)]\n"
	"void main(uint3 id : SV_DispatchThreadID)\n"
	"{\n"
	"	scene[id.xy] = float4(max(made[id.xy].rgb - apart[id.xy].rgb, 0.0), 1.0);\n"
	"}\n";
static ComPtr<ID3D12RootSignature> g_cover_signature, g_mask_signature, g_apart_signature, g_unhud_signature;
static ComPtr<ID3D12PipelineState> g_cover_pipeline, g_mask_pipeline, g_apart_pipeline, g_unhud_pipeline;
// What the HUD added to the game's last frame that was warped, and its cover; the frame's number; and the picture
// without the HUD of the picture being warped now.
static ComPtr<ID3D12Resource> g_fg_apart, g_fg_cover, g_fg_scene;
static uint64_t g_fg_like[3] = {};
static uint32_t g_fg_apart_of = 0xFFFFFFFFu;
static ComPtr<ID3D12Resource> g_cover, g_mask;
// (The two before each, and before the frame's own picture: see turn_pictures.)
static ComPtr<ID3D12Resource> g_colour_before[2], g_cover_before[2], g_mask_before[2];
static uint64_t g_mask_like[2] = {};
static bool g_passes_tried = false, g_passes = false;
static std::atomic<float> g_gun_metres{0};

// A compute pass that reads `reads` textures and writes one (and takes two numbers, if `numbers`).
static bool one_pass(const char *source, size_t size, const char *name, uint32_t reads, bool numbers, ComPtr<ID3D12RootSignature> &signature,
	ComPtr<ID3D12PipelineState> &pipeline)
{
	ID3D12Device *device = g_list_device.Get();
	ComPtr<ID3DBlob> code, errors, blob;
	if (FAILED(D3DCompile(source, size, name, nullptr, nullptr, "main", "cs_5_0", 0, 0, &code, &errors)))
	{
		say("Frame Warp: the pass '%s' did not compile: %s", name, errors != nullptr ? static_cast<const char *>(errors->GetBufferPointer()) : "?");
		return false;
	}
	D3D12_DESCRIPTOR_RANGE ranges[2] = {};
	ranges[0].RangeType = D3D12_DESCRIPTOR_RANGE_TYPE_SRV;
	ranges[0].NumDescriptors = reads;
	ranges[0].OffsetInDescriptorsFromTableStart = 0;
	ranges[1].RangeType = D3D12_DESCRIPTOR_RANGE_TYPE_UAV;
	ranges[1].NumDescriptors = 1;
	ranges[1].OffsetInDescriptorsFromTableStart = reads;
	D3D12_ROOT_PARAMETER parameters[2] = {};
	parameters[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
	parameters[0].DescriptorTable.NumDescriptorRanges = 2;
	parameters[0].DescriptorTable.pDescriptorRanges = ranges;
	parameters[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
	parameters[1].Constants.ShaderRegister = 0;
	parameters[1].Constants.Num32BitValues = 2;
	D3D12_ROOT_SIGNATURE_DESC desc = {};
	desc.NumParameters = numbers ? 2 : 1;
	desc.pParameters = parameters;
	if (FAILED(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &blob, &errors)) ||
		FAILED(device->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(), IID_PPV_ARGS(&signature))))
		return false;
	D3D12_COMPUTE_PIPELINE_STATE_DESC state = {};
	state.pRootSignature = signature.Get();
	state.CS = {code->GetBufferPointer(), code->GetBufferSize()};
	return SUCCEEDED(device->CreateComputePipelineState(&state, IID_PPV_ARGS(&pipeline)));
}

static bool pass_objects()
{
	if (g_passes_tried)
		return g_passes;
	g_passes_tried = true;
	if (!one_pass(COVER_SOURCE, sizeof(COVER_SOURCE) - 1, "cover", 2, false, g_cover_signature, g_cover_pipeline) ||
		!one_pass(MASK_SOURCE, sizeof(MASK_SOURCE) - 1, "mask", 1, true, g_mask_signature, g_mask_pipeline) ||
		!one_pass(APART_SOURCE, sizeof(APART_SOURCE) - 1, "apart", 2, false, g_apart_signature, g_apart_pipeline) ||
		!one_pass(UNHUD_SOURCE, sizeof(UNHUD_SOURCE) - 1, "unhud", 2, false, g_unhud_signature, g_unhud_pipeline))
		return false;
	for (Own &own : g_own)
	{
		// (Three for the cover's pass, two for the mask's, and three each for the three passes of frame generation's HUD.)
		D3D12_DESCRIPTOR_HEAP_DESC heap = {};
		heap.Type = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
		// (And for the black view: three for the picture of places, seven for the picture shown.)
		heap.NumDescriptors = 24;
		heap.Flags = D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE;
		if (FAILED(g_list_device->CreateDescriptorHeap(&heap, IID_PPV_ARGS(&own.views))))
			return false;
	}
	g_passes = true;
	say("Frame Warp: the add-on's own passes (the HUD's cover, the gun's mask) are ready");
	return true;
}

static bool cover_objects(uint64_t width, uint32_t height)
{
	if (!pass_objects())
		return false;
	if (g_cover == nullptr)
		g_cover = texture(DXGI_FORMAT_R8G8B8A8_UNORM, width, height, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
	return g_cover != nullptr;
}

// On `list`: the cover from the frame with the HUD and the frame without it.
static void work_out_cover(ID3D12GraphicsCommandList *list, Own &own, ID3D12Resource *shown, ID3D12Resource *scene, uint32_t width, uint32_t height)
{
	ID3D12Device *device = g_list_device.Get();
	const uint32_t step = device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
	D3D12_CPU_DESCRIPTOR_HANDLE at = own.views->GetCPUDescriptorHandleForHeapStart();
	device->CreateShaderResourceView(shown, nullptr, at);
	at.ptr += step;
	device->CreateShaderResourceView(scene, nullptr, at);
	at.ptr += step;
	device->CreateUnorderedAccessView(g_cover.Get(), nullptr, nullptr, at);
	ID3D12DescriptorHeap *heaps[] = {own.views.Get()};
	list->SetDescriptorHeaps(1, heaps);
	list->SetComputeRootSignature(g_cover_signature.Get());
	list->SetPipelineState(g_cover_pipeline.Get());
	list->SetComputeRootDescriptorTable(0, own.views->GetGPUDescriptorHandleForHeapStart());
	D3D12_RESOURCE_BARRIER barrier = transition(g_cover.Get(), REST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
	list->ResourceBarrier(1, &barrier);
	list->Dispatch((width + 7) / 8, (height + 7) / 8, 1);
	barrier = transition(g_cover.Get(), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, REST);
	list->ResourceBarrier(1, &barrier);
}

// On `list`: a pass that reads two pictures and writes a third, its views at `slot` of the heap.
static void two_into_one(ID3D12GraphicsCommandList *list, Own &own, uint32_t slot, ID3D12RootSignature *signature, ID3D12PipelineState *pipeline,
	ID3D12Resource *first, ID3D12Resource *second, ID3D12Resource *into, uint32_t width, uint32_t height)
{
	ID3D12Device *device = g_list_device.Get();
	const uint32_t step = device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
	D3D12_CPU_DESCRIPTOR_HANDLE at = own.views->GetCPUDescriptorHandleForHeapStart();
	at.ptr += static_cast<uint64_t>(slot) * step;
	device->CreateShaderResourceView(first, nullptr, at);
	at.ptr += step;
	device->CreateShaderResourceView(second, nullptr, at);
	at.ptr += step;
	device->CreateUnorderedAccessView(into, nullptr, nullptr, at);
	D3D12_GPU_DESCRIPTOR_HANDLE table = own.views->GetGPUDescriptorHandleForHeapStart();
	table.ptr += static_cast<uint64_t>(slot) * step;
	ID3D12DescriptorHeap *heaps[] = {own.views.Get()};
	list->SetDescriptorHeaps(1, heaps);
	list->SetComputeRootSignature(signature);
	list->SetPipelineState(pipeline);
	list->SetComputeRootDescriptorTable(0, table);
	D3D12_RESOURCE_BARRIER barrier = transition(into, REST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
	list->ResourceBarrier(1, &barrier);
	list->Dispatch((width + 7) / 8, (height + 7) / 8, 1);
	barrier = transition(into, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, REST);
	list->ResourceBarrier(1, &barrier);
}

// The textures for the HUD of the pictures frame generation makes (the picture's size and format).
static bool fg_hud_objects(DXGI_FORMAT format, uint64_t width, uint32_t height)
{
	if (!pass_objects())
		return false;
	const uint64_t like[3] = {width, height, static_cast<uint64_t>(format)};
	if (memcmp(like, g_fg_like, sizeof(like)) != 0)
	{
		EnterCriticalSection(&g_lock);
		for (ComPtr<ID3D12Resource> *old : {std::addressof(g_fg_apart), std::addressof(g_fg_cover), std::addressof(g_fg_scene)})
			if (*old != nullptr)
				g_retired.emplace_back(g_presents.load() + 600, std::move(*old));
		LeaveCriticalSection(&g_lock);
		g_fg_apart_of = 0xFFFFFFFFu;
		g_fg_apart = texture(DXGI_FORMAT_R16G16B16A16_FLOAT, width, height, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
		g_fg_cover = texture(DXGI_FORMAT_R8G8B8A8_UNORM, width, height, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
		g_fg_scene = texture(format, width, height, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
		memcpy(g_fg_like, like, sizeof(like));
	}
	return g_fg_apart != nullptr && g_fg_cover != nullptr && g_fg_scene != nullptr;
}

// --- A look at the warp itself (the menu's Advanced part) --------------------
// None of this is for play, and only the warp in it is NVIDIA's.
//   Freeze: the game's frames are no longer shown. The pictures of one frame are kept, and that frame is warped at
//     every present to where the camera looks and stands by then: how far one frame goes.
//   Zoom out: the aimed camera sees wider than the one the picture was drawn with, so the warped frame sits inside
//     the screen and its edges are seen.
//   Black: NVIDIA's runtime leaves the old pixel where it has nothing to warp, which cannot be told from picture.
//     To tell, a picture whose colours say each pixel's own place is warped in place of the frame. Each pixel that
//     comes out then names the pixel it was taken from. That one is put through the same cameras with its depth:
//     if it does not land here, nothing was warped here and the pixel is drawn black; if it does, the frame's own
//     pixel from there is drawn. (The way the pictures are told apart is reflex2-warp-lab's.)
static std::atomic<bool> g_freeze{false}, g_black{false}, g_black_auto{false};
static std::atomic<float> g_zoom_out{0};
struct Frozen
{
	bool have = false, has_pos = false, depth_inverted = false;
	Axes axes = {};
	float view_to_clip[16] = {};
	uint32_t depth_size[2] = {}, mask_size[2] = {};
	double pos[3] = {};
	// The frame without its HUD (or, from a game that hands none over, the frame); with its HUD and the HUD's cover, if there are those; its depth; the gun's mask.
	ComPtr<ID3D12Resource> picture, shown, cover, depth, mask;
};
static Frozen g_frozen;
static const char CODES_SOURCE[] =
	"RWTexture2D<float4> codes : register(u0);\n"
	"[numthreads(8, 8, 1)]\n"
	"void main(uint3 id : SV_DispatchThreadID)\n"
	"{\n"
	"	uint2 p = id.xy;\n"
	"	codes[p] = float4((p.x & 255) / 255.0, (p.y & 255) / 255.0, ((p.x >> 8) + ((p.y >> 8) << 4)) / 255.0, 1.0);\n"
	"}\n";
static const char LOOK_SOURCE[] =
	"Texture2D<float4> codes : register(t0);\n"
	"Texture2D<float4> picture : register(t1);\n"
	"Texture2D<float4> shown : register(t2);\n"
	"Texture2D<float4> cover : register(t3);\n"
	"Texture2D<float> depth : register(t4);\n"
	"Texture2D<float> mask : register(t5);\n"
	"RWTexture2D<float4> view : register(u0);\n"
	"cbuffer how : register(b0) { float2 size; float2 depth_size; float2 mask_size; float hud; float near_enough; };\n"
	"cbuffer cameras : register(b1) { row_major float4x4 to_drawn; row_major float4x4 to_aimed; };\n"
	"[numthreads(8, 8, 1)]\n"
	"void main(uint3 id : SV_DispatchThreadID)\n"
	"{\n"
	"	uint2 own = id.xy;\n"
	"	if (own.x >= uint(size.x) || own.y >= uint(size.y))\n"
	"		return;\n"
	"	float3 here = shown[own].rgb;\n"
	"	if (mask_size.x > 0.5 && mask[uint2((own + 0.5) * mask_size / size)] > 0.0)\n"
	"	{\n"
	"		view[own] = float4(here, 1.0);\n"
	"		return;\n"
	"	}\n"
	"	float4 e = codes[own];\n"
	"	uint r = uint(e.r * 255.0 + 0.5), g = uint(e.g * 255.0 + 0.5), b = uint(e.b * 255.0 + 0.5);\n"
	"	uint2 from = uint2(r + ((b & 15) << 8), g + ((b >> 4) << 8));\n"
	"	float3 warped = float3(0.0, 0.0, 0.0);\n"
	"	if (from.x < uint(size.x) && from.y < uint(size.y))\n"
	"	{\n"
	"		float d = depth[uint2((from + 0.5) * depth_size / size)];\n"
	"		float2 ndc = float2((from.x + 0.5) / size.x * 2.0 - 1.0, 1.0 - (from.y + 0.5) / size.y * 2.0);\n"
	"		float4 c = mul(float4(ndc, d, 1.0), to_aimed);\n"
	"		float w = max(c.w, 1e-6);\n"
	"		float2 lands = float2((c.x / w * 0.5 + 0.5) * size.x, (0.5 - c.y / w * 0.5) * size.y);\n"
	"		if (c.w > 1e-6 && abs(lands.x - (own.x + 0.5)) < near_enough && abs(lands.y - (own.y + 0.5)) < near_enough)\n"
	"			warped = picture[from].rgb;\n"
	"	}\n"
	"	float3 o = hud > 0.5 ? here + (warped - picture[own].rgb) * (1.0 - cover[own].a) : warped;\n"
	"	view[own] = float4(max(o, 0.0), 1.0);\n"
	"}\n";
static ComPtr<ID3D12RootSignature> g_codes_signature, g_look_signature;
static ComPtr<ID3D12PipelineState> g_codes_pipeline, g_look_pipeline;
// The picture of places, and the picture that is shown in the end.
static ComPtr<ID3D12Resource> g_codes, g_look;
static uint64_t g_look_like[3] = {};
static bool g_codes_filled = false, g_look_tried = false, g_look_ready = false;

static bool look_pass()
{
	ID3D12Device *device = g_list_device.Get();
	ComPtr<ID3DBlob> code, errors, blob;
	if (FAILED(D3DCompile(LOOK_SOURCE, sizeof(LOOK_SOURCE) - 1, "look", nullptr, nullptr, "main", "cs_5_0", 0, 0, &code, &errors)))
	{
		say("Frame Warp: the pass 'look' did not compile: %s", errors != nullptr ? static_cast<const char *>(errors->GetBufferPointer()) : "?");
		return false;
	}
	D3D12_DESCRIPTOR_RANGE ranges[2] = {};
	ranges[0].RangeType = D3D12_DESCRIPTOR_RANGE_TYPE_SRV;
	ranges[0].NumDescriptors = 6;
	ranges[0].OffsetInDescriptorsFromTableStart = 0;
	ranges[1].RangeType = D3D12_DESCRIPTOR_RANGE_TYPE_UAV;
	ranges[1].NumDescriptors = 1;
	ranges[1].OffsetInDescriptorsFromTableStart = 6;
	D3D12_ROOT_PARAMETER parameters[3] = {};
	parameters[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
	parameters[0].DescriptorTable.NumDescriptorRanges = 2;
	parameters[0].DescriptorTable.pDescriptorRanges = ranges;
	parameters[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
	parameters[1].Constants.ShaderRegister = 0;
	parameters[1].Constants.Num32BitValues = 8;
	// (The two cameras: read by the card from the buffer NVIDIA's runtime reads them from, when it gets there.)
	parameters[2].ParameterType = D3D12_ROOT_PARAMETER_TYPE_CBV;
	parameters[2].Descriptor.ShaderRegister = 1;
	D3D12_ROOT_SIGNATURE_DESC desc = {};
	desc.NumParameters = 3;
	desc.pParameters = parameters;
	if (FAILED(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &blob, &errors)) ||
		FAILED(device->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(), IID_PPV_ARGS(&g_look_signature))))
		return false;
	D3D12_COMPUTE_PIPELINE_STATE_DESC state = {};
	state.pRootSignature = g_look_signature.Get();
	state.CS = {code->GetBufferPointer(), code->GetBufferSize()};
	return SUCCEEDED(device->CreateComputePipelineState(&state, IID_PPV_ARGS(&g_look_pipeline)));
}

// The passes and textures for the black view (the picture's size and format).
static bool look_objects(DXGI_FORMAT format, uint64_t width, uint32_t height)
{
	if (!pass_objects())
		return false;
	if (!g_look_tried)
	{
		g_look_tried = true;
		g_look_ready = one_pass(CODES_SOURCE, sizeof(CODES_SOURCE) - 1, "codes", 2, false, g_codes_signature, g_codes_pipeline) && look_pass();
	}
	if (!g_look_ready)
		return false;
	const uint64_t like[3] = {width, height, static_cast<uint64_t>(format)};
	if (memcmp(like, g_look_like, sizeof(like)) != 0)
	{
		EnterCriticalSection(&g_lock);
		for (ComPtr<ID3D12Resource> *old : {std::addressof(g_codes), std::addressof(g_look)})
			if (*old != nullptr)
				g_retired.emplace_back(g_presents.load() + 600, std::move(*old));
		LeaveCriticalSection(&g_lock);
		g_codes = texture(DXGI_FORMAT_R8G8B8A8_UNORM, width, height, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
		g_look = texture(format, width, height, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
		g_codes_filled = false;
		memcpy(g_look_like, like, sizeof(like));
	}
	return g_codes != nullptr && g_look != nullptr;
}

// On `list`: the picture that is shown, from the places NVIDIA's runtime wrote to `in.output`. Left to be copied from.
static void rebuild(ID3D12GraphicsCommandList *list, Own &own, const WarpInputs &in, ID3D12Resource *picture, ID3D12Resource *shown, ID3D12Resource *cover)
{
	ID3D12Device *device = g_list_device.Get();
	const uint32_t step = device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
	const bool hud = shown != nullptr && cover != nullptr;
	ID3D12Resource *const reads[6] = {in.output, picture, hud ? shown : picture, hud ? cover : picture, in.depth, in.noWarpMask != nullptr ? in.noWarpMask : in.depth};
	D3D12_CPU_DESCRIPTOR_HANDLE at = own.views->GetCPUDescriptorHandleForHeapStart();
	at.ptr += 17ull * step;
	for (ID3D12Resource *one : reads)
	{
		device->CreateShaderResourceView(one, nullptr, at);
		at.ptr += step;
	}
	device->CreateUnorderedAccessView(g_look.Get(), nullptr, nullptr, at);
	D3D12_GPU_DESCRIPTOR_HANDLE table = own.views->GetGPUDescriptorHandleForHeapStart();
	table.ptr += 17ull * step;
	ID3D12DescriptorHeap *heaps[] = {own.views.Get()};
	list->SetDescriptorHeaps(1, heaps);
	list->SetComputeRootSignature(g_look_signature.Get());
	list->SetPipelineState(g_look_pipeline.Get());
	list->SetComputeRootDescriptorTable(0, table);
	// (How near a pixel must land to count: the depth is coarser than the picture in most DLSS modes.)
	const float how[8] = {static_cast<float>(in.width), static_cast<float>(in.height), static_cast<float>(in.depthWidth), static_cast<float>(in.depthHeight),
		in.noWarpMask != nullptr ? static_cast<float>(in.maskWidth) : 0.0f, static_cast<float>(in.maskHeight), hud ? 1.0f : 0.0f,
		1.5f + static_cast<float>(in.width) / static_cast<float>(std::max<uint32_t>(in.depthWidth, 1))};
	list->SetComputeRoot32BitConstants(1, 8, how, 0);
	list->SetComputeRootConstantBufferView(2, in.matrixBuffer->GetGPUVirtualAddress());
	D3D12_RESOURCE_BARRIER barrier = transition(g_look.Get(), REST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
	list->ResourceBarrier(1, &barrier);
	list->Dispatch((in.width + 7) / 8, (in.height + 7) / 8, 1);
	barrier = transition(g_look.Get(), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
	list->ResourceBarrier(1, &barrier);
}

// On `list`: a copy of a picture, to keep.
static ComPtr<ID3D12Resource> kept(ID3D12GraphicsCommandList *list, ID3D12Resource *from)
{
	if (from == nullptr)
		return nullptr;
	const D3D12_RESOURCE_DESC desc = from->GetDesc();
	ComPtr<ID3D12Resource> copy = texture(desc.Format, desc.Width, desc.Height, D3D12_RESOURCE_FLAG_NONE);
	if (copy == nullptr)
		return nullptr;
	D3D12_RESOURCE_BARRIER to[2] = {transition(from, REST, D3D12_RESOURCE_STATE_COPY_SOURCE), transition(copy.Get(), REST, D3D12_RESOURCE_STATE_COPY_DEST)};
	D3D12_RESOURCE_BARRIER back[2] = {transition(from, D3D12_RESOURCE_STATE_COPY_SOURCE, REST), transition(copy.Get(), D3D12_RESOURCE_STATE_COPY_DEST, REST)};
	list->ResourceBarrier(2, to);
	D3D12_TEXTURE_COPY_LOCATION source = {}, target = {};
	source.pResource = from;
	source.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
	target.pResource = copy.Get();
	target.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
	list->CopyTextureRegion(&target, 0, 0, 0, &source, nullptr);
	list->ResourceBarrier(2, back);
	return copy;
}

// The frozen frame is let go of (the card may still be reading it).
static void unfreeze()
{
	EnterCriticalSection(&g_lock);
	for (ComPtr<ID3D12Resource> *old : {std::addressof(g_frozen.picture), std::addressof(g_frozen.shown), std::addressof(g_frozen.cover),
			 std::addressof(g_frozen.depth), std::addressof(g_frozen.mask)})
		if (*old != nullptr)
			g_retired.emplace_back(g_presents.load() + 600, std::move(*old));
	LeaveCriticalSection(&g_lock);
	g_frozen = Frozen{};
	say("Frame Warp: the frame is no longer frozen");
}

// On `list`: the mask from the frame's depth (a texture the depth's size).
static bool work_out_mask(ID3D12GraphicsCommandList *list, Own &own, ID3D12Resource *depth, float nearest, bool inverted)
{
	if (!pass_objects())
		return false;
	const D3D12_RESOURCE_DESC desc = depth->GetDesc();
	if (desc.Format != DXGI_FORMAT_R32_FLOAT && desc.Format != DXGI_FORMAT_R16_UNORM)
		return false;
	if (g_mask_like[0] != desc.Width || g_mask_like[1] != desc.Height)
	{
		EnterCriticalSection(&g_lock);
		for (ComPtr<ID3D12Resource> *old : {std::addressof(g_mask), std::addressof(g_mask_before[0]), std::addressof(g_mask_before[1])})
			if (*old != nullptr)
				g_retired.emplace_back(g_presents.load() + 600, std::move(*old));
		LeaveCriticalSection(&g_lock);
		g_mask_like[0] = g_mask_like[1] = 0;
	}
	if (g_mask == nullptr)
	{
		g_mask = texture(DXGI_FORMAT_R8_UNORM, desc.Width, desc.Height, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
		if (g_mask == nullptr)
			return false;
		g_mask_like[0] = desc.Width;
		g_mask_like[1] = desc.Height;
	}
	ID3D12Device *device = g_list_device.Get();
	const uint32_t step = device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
	D3D12_CPU_DESCRIPTOR_HANDLE at = own.views->GetCPUDescriptorHandleForHeapStart();
	at.ptr += 3ull * step;
	device->CreateShaderResourceView(depth, nullptr, at);
	at.ptr += step;
	device->CreateUnorderedAccessView(g_mask.Get(), nullptr, nullptr, at);
	D3D12_GPU_DESCRIPTOR_HANDLE table = own.views->GetGPUDescriptorHandleForHeapStart();
	table.ptr += 3ull * step;
	ID3D12DescriptorHeap *heaps[] = {own.views.Get()};
	list->SetDescriptorHeaps(1, heaps);
	list->SetComputeRootSignature(g_mask_signature.Get());
	list->SetPipelineState(g_mask_pipeline.Get());
	list->SetComputeRootDescriptorTable(0, table);
	const float how[2] = {nearest, inverted ? 1.0f : 0.0f};
	list->SetComputeRoot32BitConstants(1, 2, how, 0);
	D3D12_RESOURCE_BARRIER barrier = transition(g_mask.Get(), REST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
	list->ResourceBarrier(1, &barrier);
	list->Dispatch(static_cast<uint32_t>((desc.Width + 7) / 8), (desc.Height + 7) / 8, 1);
	barrier = transition(g_mask.Get(), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, REST);
	list->ResourceBarrier(1, &barrier);
	return true;
}

// A look at one warp: with a file framewarp-dump.on next to the add-on (or
// in the self-test), the pictures of one warp are written next to it as
// framewarp-dump-shown.bmp (the frame as the game made it, HUD and all),
// -scene.bmp (without its HUD), -cover.bmp (the HUD's cover, white is all),
// -warped.bmp (what went to the screen) and -depth.bin (the frame's depth,
// row after row of 32-bit floats).
static int g_dump = 0; // 1 wanted, 2 on its way back from the card
static uint64_t g_dump_sent = 0;
static ComPtr<ID3D12Resource> g_dump_buffer[5];
static D3D12_PLACED_SUBRESOURCE_FOOTPRINT g_dump_print[5];
static double g_dump_angle = 0;
static float g_dump_projection[2] = {};

static bool dump_record(ID3D12GraphicsCommandList *list, ID3D12Resource *const pictures[5])
{
	ID3D12Resource *use[5] = {};
	for (int i = 0; i < 5; i++)
	{
		g_dump_buffer[i].Reset();
		if (pictures[i] == nullptr)
			continue;
		const D3D12_RESOURCE_DESC desc = pictures[i]->GetDesc();
		if (desc.Format != (i == 4 ? DXGI_FORMAT_R32_FLOAT : DXGI_FORMAT_R8G8B8A8_UNORM))
		{
			if (i == 4)
				continue;
			return false;
		}
		uint64_t bytes = 0;
		g_device->GetCopyableFootprints(&desc, 0, 1, 0, &g_dump_print[i], nullptr, nullptr, &bytes);
		D3D12_HEAP_PROPERTIES heap = {};
		heap.Type = D3D12_HEAP_TYPE_READBACK;
		D3D12_RESOURCE_DESC buffer = {};
		buffer.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
		buffer.Width = bytes;
		buffer.Height = 1;
		buffer.DepthOrArraySize = 1;
		buffer.MipLevels = 1;
		buffer.SampleDesc.Count = 1;
		buffer.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
		if (FAILED(g_device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &buffer, D3D12_RESOURCE_STATE_COPY_DEST, nullptr, IID_PPV_ARGS(&g_dump_buffer[i]))))
			return false;
		use[i] = pictures[i];
	}
	for (int i = 0; i < 5; i++)
	{
		if (use[i] == nullptr)
			continue;
		// (The fourth is the warped picture, which is a copy's source as it is.)
		D3D12_RESOURCE_BARRIER barrier = transition(use[i], REST, D3D12_RESOURCE_STATE_COPY_SOURCE);
		if (i != 3)
			list->ResourceBarrier(1, &barrier);
		D3D12_TEXTURE_COPY_LOCATION source = {}, target = {};
		source.pResource = use[i];
		source.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
		target.pResource = g_dump_buffer[i].Get();
		target.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
		target.PlacedFootprint = g_dump_print[i];
		list->CopyTextureRegion(&target, 0, 0, 0, &source, nullptr);
		barrier = transition(use[i], D3D12_RESOURCE_STATE_COPY_SOURCE, REST);
		if (i != 3)
			list->ResourceBarrier(1, &barrier);
	}
	return true;
}

static void dump_write()
{
	static const wchar_t *const names[5] = {L"framewarp-dump-shown.bmp", L"framewarp-dump-scene.bmp", L"framewarp-dump-cover.bmp", L"framewarp-dump-warped.bmp",
		L"framewarp-dump-depth.bin"};
	int written = 0;
	uint32_t depth_size[2] = {};
	for (int i = 0; i < 5; i++)
	{
		const uint32_t width = g_dump_print[i].Footprint.Width, height = g_dump_print[i].Footprint.Height, pitch = g_dump_print[i].Footprint.RowPitch;
		void *map = nullptr;
		if (g_dump_buffer[i] == nullptr || FAILED(g_dump_buffer[i]->Map(0, nullptr, &map)))
			continue;
		if (FILE *file = _wfsopen(beside(names[i]).c_str(), L"wb", _SH_DENYWR))
		{
			if (i == 4)
			{
				for (uint32_t y = 0; y < height; y++)
					fwrite(static_cast<const uint8_t *>(map) + g_dump_print[i].Offset + static_cast<size_t>(y) * pitch, 4, width, file);
				depth_size[0] = width;
				depth_size[1] = height;
			}
			else
			{
				BITMAPFILEHEADER head = {};
				BITMAPINFOHEADER info = {};
				head.bfType = 0x4D42;
				head.bfOffBits = sizeof(head) + sizeof(info);
				head.bfSize = head.bfOffBits + width * height * 3;
				info.biSize = sizeof(info);
				info.biWidth = static_cast<LONG>(width);
				info.biHeight = -static_cast<LONG>(height);
				info.biPlanes = 1;
				info.biBitCount = 24;
				fwrite(&head, sizeof(head), 1, file);
				fwrite(&info, sizeof(info), 1, file);
				std::vector<uint8_t> line((width * 3 + 3) & ~3u);
				for (uint32_t y = 0; y < height; y++)
				{
					const uint8_t *from = static_cast<const uint8_t *>(map) + g_dump_print[i].Offset + static_cast<size_t>(y) * pitch;
					for (uint32_t x = 0; x < width; x++)
					{
						const bool cover = i == 2;
						line[x * 3 + 0] = from[x * 4 + (cover ? 3 : 2)];
						line[x * 3 + 1] = from[x * 4 + (cover ? 3 : 1)];
						line[x * 3 + 2] = from[x * 4 + (cover ? 3 : 0)];
					}
					fwrite(line.data(), 1, line.size(), file);
				}
			}
			fclose(file);
			written++;
		}
		g_dump_buffer[i]->Unmap(0, nullptr);
		g_dump_buffer[i].Reset();
	}
	DeleteFileW(beside(L"framewarp-dump.on").c_str());
	say("Frame Warp: the pictures of one warp (by %.3f degrees) are written next to the add-on: %d of 5; depth %ux%u, a point z metres away has depth %.9g + %.9g / z",
		g_dump_angle * 57.29577951308232, written, depth_size[0], depth_size[1], g_dump_projection[0], g_dump_projection[1]);
}static uint64_t g_present_simulated_us = 0;
static std::atomic<uint64_t> g_lag_sum_us{0}, g_lag_count{0}, g_lag_most_us{0}, g_behind_sum{0};
static HANDLE g_sent_event = nullptr;

static void open_gate(uint64_t gate)
{
	EnterCriticalSection(&g_late_lock);
	if (g_gate != nullptr && g_gate->GetCompletedValue() < gate)
		g_gate->Signal(gate);
	LeaveCriticalSection(&g_late_lock);
}

// The warps as the card ran them: by how much, and by how much they would have been had their frames not been drawn
// ahead (from the game's own camera to the same aim). (Under g_late_lock.)
struct Final
{
	uint64_t count = 0;
	double sum = 0, most = 0, bare_sum = 0, bare_most = 0;
};
static Final g_final;

// The report the warp is aimed by: the newest, or with an input delay the newest that had come that long ago; never
// one older than `floor`, the one the game drew the frame from (the frame is not turned back past its own camera).
// A picture frame generation made has a camera of its own, between two of the game's: for it `floor` is the report
// the game drew the frame before from, and the mouse is not looked up earlier than `floor_us`, the time its camera
// is of.
static uint64_t report_to_aim_by(uint64_t newest, uint64_t floor, uint64_t now, uint64_t further_us = 0, uint64_t floor_us = 0)
{
	const uint64_t delay = static_cast<uint64_t>(std::clamp(g_input_delay_ms.load(std::memory_order_relaxed), 0, INPUT_DELAY_MOST)) * 1000 + further_us;
	if (delay == 0 || now < delay)
		return newest;
	const uint64_t aim_us = std::max(now - delay, floor_us);
	uint64_t report = newest;
	for (uint64_t steps = 0; report > floor && steps < ARRIVED - 2 && g_arrived[report % ARRIVED].us > aim_us; steps++)
		report--;
	return report;
}

// The warp's cameras once more, with the mouse as it is now (or as it was the input delay ago). (Under g_late_lock.)
static bool aim_again(Own &own, uint64_t now)
{
	if (!own.again || own.map == nullptr)
		return false;
	double turn[2] = {own.turn[0], own.turn[1]};
	uint64_t used = 0;
	if (own.again_mouse)
	{
		const uint64_t newest = g_arrived_count.load(std::memory_order_acquire);
		used = report_to_aim_by(newest, own.took, now, own.earlier_us, own.floor_us);
		const Arrived &latest = g_arrived[used % ARRIVED];
		const double counts[2] = {static_cast<double>(latest.sum_x - own.base[0]), static_cast<double>(latest.sum_y - own.base[1])};
		const double steepest = 1.4, pitch = pitch_of(own.axes.fwd), game_pitch = pitch - own.lead[1];
		turn[0] = own.per_count[0] * counts[0] - own.lead[0];
		turn[1] = own.per_count[1] * counts[1];
		turn[1] = (std::fabs(game_pitch) < steepest ? std::clamp(game_pitch + turn[1], -steepest, steepest) : game_pitch) - pitch;
	}
	const Axes target = turned(own.axes, turn[0], turn[1]);
	// (Too far: the cameras stay as they were written at the present.)
	if (!(between(own.axes.fwd, target.fwd) < 0.6))
		return false;
	float rendered[16], aimed[16], both[32];
	// To where the newest camera the game has handed over stands by now.
	double moved[3] = {};
	if (own.place)
	{
		Next next;
		{
			std::lock_guard<std::mutex> hold(g_next_lock);
			next = g_next;
		}
		if (own.any_distance)
		{
			for (int i = 0; i < 3 && next.serial != 0; i++)
				moved[i] = next.pos[i] - own.pos[i];
		}
		else if (next.serial > own.handed)
			stepped(own.pos, next.pos, moved);
	}
	world_to_view(own.rendered, rendered);
	world_to_view_at(target, moved, aimed);
	Latewarp::buildMatrixBuffer(both, aimed, own.clip_aimed[5] != 0 ? own.clip_aimed : own.view_to_clip, rendered, own.view_to_clip);
	memcpy(own.map, both, sizeof(both));
	own.aimed_us = now;
	rec("A,%llu,%llu,%llu,%.7f,%.7f,%d\n", now, own.handed, used, turn[0], turn[1], own.extra ? 1 : 0);
	if (own.extra)
		return true;
	const double by = between(own.axes.fwd, target.fwd), bare = between(turned(own.axes, -own.lead[0], -own.lead[1]).fwd, target.fwd);
	g_final.count++;
	g_final.sum += by;
	g_final.most = std::max(g_final.most, by);
	g_final.bare_sum += bare;
	g_final.bare_most = std::max(g_final.bare_most, bare);
	own.moving = own.moving || now - g_last_report_us.load(std::memory_order_relaxed) < 30000;
	return true;
}

static DWORD WINAPI watch_the_card(void *)
{
	SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
	const HANDLE finished = CreateEventW(nullptr, FALSE, FALSE, nullptr);
	uint64_t seen = 0, since = now_us(), game_sum = 0, game_count = 0, warp_sum = 0, warp_count = 0;
	for (;;)
	{
		WaitForSingleObject(g_sent_event, 500);
		const uint64_t sent = g_sent_known.load();
		ID3D12Fence *fence = g_fence.Get();
		if (fence == nullptr || finished == nullptr)
			continue;
		while (seen < sent)
		{
			const uint64_t next = seen + 1;
			// (Found done already, and not the newest: when it was done is not known.)
			bool timed = true;
			if (fence->GetCompletedValue() < next)
			{
				if (FAILED(fence->SetEventOnCompletion(next, finished)) || WaitForSingleObject(finished, 1000) != WAIT_OBJECT_0)
					break;
			}
			else if (next < sent)
				timed = false;
			seen = next;
			const uint64_t done = now_us(), simulated = g_sent_simulated_us[seen % 64].load();
			const uint8_t kind = g_sent_kind[seen % 64].load();
			Own &own = g_own[g_sent_slot[seen % 64].load() % 4];
			if (kind == 1)
			{
				// The card has the game's frame done and waits at the gate: the cameras once more, and on.
				const uint64_t gate = g_sent_gate[seen % 64].load();
				EnterCriticalSection(&g_late_lock);
				if (g_gate != nullptr && g_gate->GetCompletedValue() < gate)
				{
					if (aim_again(own, done))
					{
						g_late_count++;
						g_late_sum_us += done - own.handed_us;
					}
					if (own.camera_us != 0 && done > own.camera_us && done - own.camera_us < 200000)
					{
						const uint64_t reach = done - own.camera_us, before = g_reach_us.load(std::memory_order_relaxed);
						g_reach_us.store(before == 0 ? reach : static_cast<uint64_t>(static_cast<double>(before) + (static_cast<double>(reach) - static_cast<double>(before)) * 0.05),
							std::memory_order_relaxed);
						own.camera_us = 0;
					}
					g_gate->Signal(gate);
				}
				LeaveCriticalSection(&g_late_lock);
				continue;
			}
			if (kind == 2 && timed)
			{
				EnterCriticalSection(&g_late_lock);
				const uint64_t aimed = own.aimed_us;
				const bool moving = own.moving;
				LeaveCriticalSection(&g_late_lock);
				const uint64_t lag = done - aimed;
				if (done > aimed && lag < 1000000)
				{
					g_lag_sum_us += lag;
					g_lag_count++;
					if (lag > g_lag_most_us.load())
						g_lag_most_us = lag;
					if (moving)
					{
						warp_sum += lag;
						warp_count++;
					}
				}
			}
			if (timed && simulated != 0 && done > simulated && done - simulated < 1000000)
			{
				game_sum += done - simulated;
				game_count++;
			}
			if (done - since >= 500000)
			{
				if (game_count != 0)
				{
					g_osd_game_ms = static_cast<float>(game_sum / 1e3 / game_count);
					g_game_delay_us = game_sum / game_count;
				}
				if (warp_count >= 3)
				{
					g_osd_warp_ms = static_cast<float>(warp_sum / 1e3 / warp_count);
					g_osd_warp_at_us = done;
				}
				since = done;
				game_sum = game_count = warp_sum = warp_count = 0;
			}
		}
	}
}

// A gate the watching thread has not opened in a quarter of a second is opened here: the card is never left waiting.
static void open_stale_gates(uint64_t now)
{
	if (g_gate == nullptr)
		return;
	const uint64_t open = g_gate->GetCompletedValue();
	for (uint64_t gate = g_gates; gate > open && g_gates - gate < 60; gate--)
	{
		if (now - g_gate_at_us[gate % 64] < 250000)
			continue;
		open_gate(gate);
		g_gates_forced++;
		break;
	}
}
static void wait_for(uint64_t value)
{
	if (g_fence == nullptr || g_fence->GetCompletedValue() >= value)
		return;
	if (SUCCEEDED(g_fence->SetEventOnCompletion(value, g_done)))
		WaitForSingleObject(g_done, 2000);
}

// --- Frames of the add-on's own, between the game's -----------------------------

// The game's newest finished frame is warped once more, to where the mouse
// points by then, and shown, a number of times before the game's next frame is
// finished. No new picture of the world is made: only the turn (and the walk)
// is newer. This is the add-on's own; NVIDIA's Frame Warp in THE FINALS warps
// each frame once. Each such frame is one more of NVIDIA's warps of the same
// inputs.
//
// Measured in Cyberpunk 2077: work handed to the game's own queue is done by
// the card about 11 ms later (behind the game's frame), work handed to a queue
// of the add-on's own about 1.6 ms later. And the game names the swap chain's
// next buffer a frame's work before the card fills it. So these frames go
// through a queue of the add-on's own to a swap chain of its own, in a window
// of its own that covers the game's and lets the mouse through. Every frame
// seen is then the add-on's: the game's frames that are not warped are shown
// there as the game made them.
static std::atomic<int> g_extra_fps{0};
// (The most that can be asked for by number. One more than it: no limit, each is sent as soon as the card has the one before done.)
static const int EXTRA_MOST = 1000;
static std::atomic<bool> g_menu_open{false}, g_over_showing{false};
// A test, from a file framewarp-layer-test.txt beside the add-on (looked up a few times a second), of what it is about
// these frames that makes the game's own frames older: 1: the frames between the game's are warped on the card but not
// shown; 2: they are shown but not warped (the warp of the game's frame, again); 3: there are none; 5: the layer is a
// small square in the corner of the game's window; 6: the layer is presented to but hidden; 7: the game's frames are not
// held back. (Measured with 1: the game's frames as fresh as without the layer; with 2: as old as with all of it. So it
// is the showing, not the warps' work on the card.)
//
// While the layer is shown, the game's frame is not handed on before the card has the one before done (the add-on's
// own; not NVIDIA's). Measured at 2560x1440, 56 to 58 frames a second, 250 to 290 a second shown: without it the card
// had each of the game's frames whole 46 to 49 ms after its present, with 4 earlier steps unfinished at the hand-over,
// and the warps were by 3.2 to 4.2 degrees on average; with it 18.7 ms, none unfinished, 0.75 to 1.2 degrees, and the
// game's frames a second the same. Each frame is held 7 to 8 ms.
static std::atomic<int> g_layer_test{0};
// The game's frames a second and the frames a second shown (the layer's, while it is over the game), for the counters,
// over a second. A time the layer had nothing new to show (the aim as it was) counts as shown: the picture on the screen
// was the one a new frame would have been. Counting only new pictures, the number went up and down with the mouse.
static std::atomic<float> g_fps_base{0}, g_fps_shown{0};
// The game's own frames a second: without the pictures frame generation makes of them.
static std::atomic<float> g_fps_game{0};
// The counters on screen (the menu's Advanced part): the small ones not shown, and a big one on black.
static std::atomic<bool> g_osd_hide{false}, g_osd_big{false};
// The presents that were the first of one of the game's frames.
static std::atomic<uint64_t> g_game_frames{0};
static std::atomic<HWND> g_over_window{nullptr};
// NVIDIA's runtime, used by one thread at a time; and a count that goes up when the picture's textures are let go.
static std::mutex g_ngx_lock;
static std::atomic<uint64_t> g_epoch{0};

// One of the game's frames as it was taken at its present: what it takes to show it, and to warp it once more.
struct Taken
{
	bool warp = false;
	uint64_t epoch = 0, at_us = 0, ready = 0;
	// (Its pictures are whole once the card has passed `ready` on this fence.)
	ComPtr<ID3D12Fence> fence;
	WarpInputs in;
	float both[32] = {}, rendered[16] = {}, aimed[16] = {}, view_to_clip[16] = {};
	Own aim;
	ComPtr<ID3D12Resource> colour, depth, hudless, ui, mask;
	uint32_t width = 0, height = 0;
	DXGI_FORMAT format = DXGI_FORMAT_UNKNOWN;
};
static std::mutex g_taken_lock;
static std::deque<Taken> g_queue_of_taken;
// (The thread that presents.)
static bool g_taken_now = false;

struct Over
{
	std::atomic<uint64_t> shown{0}, warped{0}, plain{0}, same{0}, busy{0}, failed{0}, taken{0}, dropped{0}, timed{0}, lag_sum_us{0}, lag_most_us{0}, present_most_us{0};
	// Warped but not shown, shown again but not warped (the test), and how long after its present the card had each of the game's frames whole.
	std::atomic<uint64_t> unseen{0}, again{0}, age_sum_us{0}, age_most_us{0}, held{0}, held_sum_us{0}, presents{0};
};
static Over g_over;

// The aim of a warp, for one more warp of the same frame.
static void copy_aim(Own &to, const Own &from)
{
	to.axes = from.axes;
	memcpy(to.view_to_clip, from.view_to_clip, sizeof(to.view_to_clip));
	memcpy(to.per_count, from.per_count, sizeof(to.per_count));
	memcpy(to.base, from.base, sizeof(to.base));
	to.rendered = from.rendered;
	to.earlier_us = from.earlier_us;
	to.floor_us = from.floor_us;
	memcpy(to.clip_aimed, from.clip_aimed, sizeof(to.clip_aimed));
	to.any_distance = from.any_distance;
	to.took = from.took;
	memcpy(to.turn, from.turn, sizeof(to.turn));
	to.place = from.place;
	to.handed = from.handed;
	memcpy(to.pos, from.pos, sizeof(to.pos));
	memcpy(to.lead, from.lead, sizeof(to.lead));
	to.again = from.again;
	to.again_mouse = from.again_mouse;
	to.simulated_us = from.simulated_us;
}

// Each frame's pictures are in textures of their own, three in turn: the frame being shown keeps its own while the
// game's next are written. (The thread that presents, once for each frame taken.)
static void turn_pictures()
{
	std::swap(g_colour, g_colour_before[0]);
	std::swap(g_colour_before[0], g_colour_before[1]);
	std::swap(g_cover, g_cover_before[0]);
	std::swap(g_cover_before[0], g_cover_before[1]);
	std::swap(g_mask, g_mask_before[0]);
	std::swap(g_mask_before[0], g_mask_before[1]);
}

// A frame of the game's that is not warped (the mouse still, a menu): taken as it is. (The thread that presents.)
static ComPtr<ID3D12GraphicsCommandList> g_plain_list;
static ID3D12CommandList *g_plain_inside = nullptr;
static thread_local bool t_making_plain = false;
static ComPtr<ID3D12CommandAllocator> g_plain_allocator[4];
static uint64_t g_plain_sent_of[4] = {}, g_plain_sent = 0, g_plains = 0;
static ComPtr<ID3D12Fence> g_plain_fence;

static void take_plain(reshade::api::command_queue *queue, reshade::api::swapchain *swapchain)
{
	if (swapchain->get_device()->get_api() != reshade::api::device_api::d3d12)
		return;
	ID3D12Resource *back = reinterpret_cast<ID3D12Resource *>(swapchain->get_current_back_buffer().handle);
	ID3D12CommandQueue *native_queue = reinterpret_cast<ID3D12CommandQueue *>(queue->get_native());
	ID3D12Device *device = g_list_device.Get();
	// (The picture's textures are made at the first warp: none taken before that.)
	if (back == nullptr || native_queue == nullptr || device == nullptr || g_output == nullptr || g_done == nullptr)
		return;
	const D3D12_RESOURCE_DESC desc = back->GetDesc();
	const uint64_t like[3] = {desc.Width, desc.Height, static_cast<uint64_t>(desc.Format)};
	if (memcmp(like, g_picture_like, sizeof(like)) != 0)
		return;
	if (g_plain_list == nullptr)
	{
		if (g_plain_fence != nullptr || FAILED(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&g_plain_fence))))
			return;
		for (ComPtr<ID3D12CommandAllocator> &allocator : g_plain_allocator)
			if (FAILED(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&allocator))))
				return;
		ComPtr<ID3D12GraphicsCommandList> list;
		t_making_plain = true;
		const HRESULT made = device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, g_plain_allocator[0].Get(), nullptr, IID_PPV_ARGS(&list));
		t_making_plain = false;
		if (FAILED(made))
			return;
		list->Close();
		if (g_plain_inside == nullptr)
			g_plain_inside = list.Get();
		g_plain_list = list;
	}
	const DXGI_FORMAT written = g_output->GetDesc().Format;
	turn_pictures();
	if (g_colour == nullptr && (g_colour = texture(written, desc.Width, desc.Height, D3D12_RESOURCE_FLAG_NONE)) == nullptr)
		return;
	const int slot = static_cast<int>(g_plains++ % 4);
	if (g_plain_fence->GetCompletedValue() < g_plain_sent_of[slot] && SUCCEEDED(g_plain_fence->SetEventOnCompletion(g_plain_sent_of[slot], g_done)))
		WaitForSingleObject(g_done, 2000);
	if (FAILED(g_plain_allocator[slot]->Reset()) || FAILED(g_plain_list->Reset(g_plain_allocator[slot].Get(), nullptr)))
		return;
	ID3D12GraphicsCommandList *list = g_plain_list.Get();
	D3D12_RESOURCE_BARRIER barriers[2] = {transition(back, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_COPY_SOURCE),
		transition(g_colour.Get(), REST, D3D12_RESOURCE_STATE_COPY_DEST)};
	list->ResourceBarrier(2, barriers);
	list->CopyResource(g_colour.Get(), back);
	barriers[0] = transition(back, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_PRESENT);
	barriers[1] = transition(g_colour.Get(), D3D12_RESOURCE_STATE_COPY_DEST, REST);
	list->ResourceBarrier(2, barriers);
	if (FAILED(list->Close()))
		return;
	ID3D12CommandList *lists[] = {g_plain_inside};
	native_queue->ExecuteCommandLists(1, lists);
	g_plain_sent_of[slot] = ++g_plain_sent;
	native_queue->Signal(g_plain_fence.Get(), g_plain_sent);
	Taken taken;
	taken.epoch = g_epoch.load();
	taken.at_us = now_us();
	taken.fence = g_plain_fence;
	taken.ready = g_plain_sent;
	taken.colour = g_colour;
	taken.width = static_cast<uint32_t>(desc.Width);
	taken.height = desc.Height;
	taken.format = written;
	std::lock_guard<std::mutex> hold(g_taken_lock);
	g_queue_of_taken.push_back(std::move(taken));
	g_taken_now = true;
}

// The add-on's own thread, queue, window and swap chain.
static ComPtr<ID3D12GraphicsCommandList> g_extra_list;
static ID3D12CommandList *g_extra_inside = nullptr;
static thread_local bool t_making_extra = false;
static ComPtr<ID3D12CommandAllocator> g_extra_allocator;
static Own *g_extra_own = nullptr;
static ComPtr<ID3D12CommandQueue> g_over_queue;
static ComPtr<ID3D12Fence> g_over_fence;
static std::atomic<uint64_t> g_over_sent{0};

static bool over_objects()
{
	if (g_extra_list != nullptr)
		return true;
	static bool tried = false;
	ID3D12Device *device = g_list_device.Get();
	if (tried || device == nullptr || g_device == nullptr)
		return false;
	tried = true;
	g_extra_own = new Own;
	D3D12_COMMAND_QUEUE_DESC queue = {};
	queue.Type = D3D12_COMMAND_LIST_TYPE_DIRECT;
	queue.Priority = D3D12_COMMAND_QUEUE_PRIORITY_HIGH;
	D3D12_HEAP_PROPERTIES heap = {};
	heap.Type = D3D12_HEAP_TYPE_UPLOAD;
	D3D12_RESOURCE_DESC desc = {};
	desc.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
	desc.Width = 256;
	desc.Height = 1;
	desc.DepthOrArraySize = 1;
	desc.MipLevels = 1;
	desc.SampleDesc.Count = 1;
	desc.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
	void *map = nullptr;
	if (FAILED(g_device->CreateCommandQueue(&queue, IID_PPV_ARGS(&g_over_queue))) ||
		FAILED(g_device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&g_over_fence))) ||
		FAILED(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&g_extra_allocator))) ||
		FAILED(device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, nullptr,
			IID_PPV_ARGS(&g_extra_own->buffer))) ||
		FAILED(g_extra_own->buffer->Map(0, nullptr, &map)))
	{
		say("Frame Warp extra: the add-on's own queue could not be made");
		return false;
	}
	g_extra_own->map = static_cast<float *>(map);
	g_extra_own->extra = true;
	t_making_extra = true;
	ComPtr<ID3D12GraphicsCommandList> list;
	const HRESULT made = device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, g_extra_allocator.Get(), nullptr, IID_PPV_ARGS(&list));
	t_making_extra = false;
	if (FAILED(made))
		return false;
	list->Close();
	if (g_extra_inside == nullptr)
		g_extra_inside = list.Get();
	g_extra_list = list;
	say("Frame Warp extra: the add-on has a queue of its own on the card");
	return true;
}

// The game's frames a second and the frames a second shown, written on the layer (ReShade's own counter is drawn on the
// game's frames, which are under it). (The buffer is the big counter's size; the small one is written in a corner of it.)
static const UINT LABEL_WIDTH = 768, LABEL_HEIGHT = 288, LABEL_SMALL_WIDTH = 256, LABEL_SMALL_HEIGHT = 48;

// The big counter (the menu's Advanced part). Its words and digits are painted once, by GDI, into one picture. What
// it shows is then put together out of pieces of that picture: by ReShade on the game's own frames, and copied piece
// by piece into the layer's label while the layer is shown.
struct Piece
{
	int x = 0, y = 0, w = 0, h = 0;
};
enum
{
	NAME_FPS,
	NAME_BASE,
	NAME_GEN,
	NAME_SHOWN,
	NAME_LATENCY,
	NAMES
};
static const UINT ATLAS_WIDTH = 512, ATLAS_HEIGHT = 384;
static const int BIG_PAD_X = 32, BIG_PAD_Y = 18, BIG_GAP = 44, BIG_UNIT_GAP = 11;
struct Big
{
	bool ready = false;
	// (Red, green, blue and all of alpha, a byte each.)
	std::vector<uint32_t> pixels;
	Piece digit[10], dash, names[NAMES], ms;
	// A digit's width, a row's height, the whole width; where the letters stand in a piece.
	int cell = 0, row = 0, width = 0, value_ascent = 0, name_ascent = 0;
};
static Big g_big;
static std::once_flag g_big_once;

static bool big_ready()
{
	std::call_once(g_big_once, [] {
		const HDC dc = CreateCompatibleDC(nullptr);
		BITMAPINFO info = {};
		info.bmiHeader.biSize = sizeof(info.bmiHeader);
		info.bmiHeader.biWidth = ATLAS_WIDTH;
		info.bmiHeader.biHeight = -static_cast<LONG>(ATLAS_HEIGHT);
		info.bmiHeader.biPlanes = 1;
		info.bmiHeader.biBitCount = 32;
		info.bmiHeader.biCompression = BI_RGB;
		void *memory = nullptr;
		const HBITMAP bitmap = dc != nullptr ? CreateDIBSection(dc, &info, DIB_RGB_COLORS, &memory, nullptr, 0) : nullptr;
		const HFONT value = CreateFontW(-58, 0, 0, 0, FW_BOLD, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY,
			DEFAULT_PITCH | FF_SWISS, L"Segoe UI");
		const HFONT name = CreateFontW(-26, 0, 0, 0, FW_SEMIBOLD, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY,
			DEFAULT_PITCH | FF_SWISS, L"Segoe UI");
		if (bitmap != nullptr && memory != nullptr && value != nullptr && name != nullptr)
		{
			const HGDIOBJ bitmap_before = SelectObject(dc, bitmap);
			memset(memory, 0, ATLAS_WIDTH * ATLAS_HEIGHT * 4);
			SetBkMode(dc, TRANSPARENT);
			// The digits (and a dash, for a number not known yet), each in a cell of the widest's width: white.
			const HGDIOBJ font_before = SelectObject(dc, value);
			TEXTMETRICW metrics = {};
			GetTextMetricsW(dc, &metrics);
			const int value_height = metrics.tmHeight;
			g_big.value_ascent = metrics.tmAscent;
			SetTextColor(dc, RGB(255, 255, 255));
			int cell = 0;
			for (wchar_t c = L'0'; c <= L'9'; c++)
			{
				SIZE size = {};
				GetTextExtentPoint32W(dc, &c, 1, &size);
				cell = std::max(cell, static_cast<int>(size.cx));
			}
			cell += 2;
			int x = 2, y = 2;
			for (int i = 0; i <= 10; i++)
			{
				const wchar_t c = i < 10 ? static_cast<wchar_t>(L'0' + i) : L'-';
				SIZE size = {};
				GetTextExtentPoint32W(dc, &c, 1, &size);
				TextOutW(dc, x + (cell - static_cast<int>(size.cx)) / 2, y, &c, 1);
				(i < 10 ? g_big.digit[i] : g_big.dash) = {x, y, cell, value_height};
				x += cell + 2;
			}
			// The words, one under the other: grey, smaller, a little apart.
			SelectObject(dc, name);
			GetTextMetricsW(dc, &metrics);
			g_big.name_ascent = metrics.tmAscent;
			SetTextColor(dc, RGB(150, 158, 172));
			SetTextCharacterExtra(dc, 1);
			static const wchar_t *const WORDS[NAMES + 1] = {L"FPS", L"BASE FPS", L"FRAME GEN FPS", L"SHOWN FPS", L"LATENCY", L"ms"};
			y += value_height + 4;
			int widest = 0;
			for (int i = 0; i <= NAMES; i++)
			{
				const int length = static_cast<int>(wcslen(WORDS[i]));
				SIZE size = {};
				GetTextExtentPoint32W(dc, WORDS[i], length, &size);
				TextOutW(dc, 2, y, WORDS[i], length);
				(i < NAMES ? g_big.names[i] : g_big.ms) = {2, y, static_cast<int>(size.cx) + 2, static_cast<int>(metrics.tmHeight)};
				if (i < NAMES)
					widest = std::max(widest, static_cast<int>(size.cx) + 2);
				y += metrics.tmHeight + 2;
			}
			GdiFlush();
			g_big.cell = cell;
			g_big.row = value_height - 4;
			g_big.width = BIG_PAD_X + widest + BIG_GAP + 4 * cell + BIG_UNIT_GAP + g_big.ms.w + BIG_PAD_X;
			const uint32_t *const bits = static_cast<const uint32_t *>(memory);
			g_big.pixels.resize(ATLAS_WIDTH * ATLAS_HEIGHT);
			for (UINT i = 0; i < ATLAS_WIDTH * ATLAS_HEIGHT; i++)
				g_big.pixels[i] = ((bits[i] >> 16) & 255) | (bits[i] & 0xFF00) | ((bits[i] & 255) << 16) | 0xFF000000u;
			g_big.ready = x <= static_cast<int>(ATLAS_WIDTH) && y <= static_cast<int>(ATLAS_HEIGHT) && g_big.width <= static_cast<int>(LABEL_WIDTH) &&
				BIG_PAD_Y * 2 + 3 * g_big.row + 4 <= static_cast<int>(LABEL_HEIGHT);
			SelectObject(dc, font_before);
			SelectObject(dc, bitmap_before);
		}
		if (value != nullptr)
			DeleteObject(value);
		if (name != nullptr)
			DeleteObject(name);
		if (bitmap != nullptr)
			DeleteObject(bitmap);
		if (dc != nullptr)
			DeleteDC(dc);
		if (!g_big.ready)
			say("Frame Warp: the big counter could not be painted; it is not shown");
	});
	return g_big.ready;
}

// What the big counter says: the frames a second (the game's own and the pictures shown apart, where frame generation
// or the extra frames make more of them), and the mouse's delay as it is now, one number. How many rows.
struct BigRow
{
	int name = 0, value = -1;
	bool unit = false;
};
static int big_rows(BigRow rows[3])
{
	const bool on = g_on.load() && !g_gave_up.load();
	const auto whole = [](float number) { return number > 0 ? static_cast<int>(number + 0.5f) : 0; };
	const int presents = whole(g_fps_base.load());
	int count = 0;
	// (While the menu's frame generation runs: the two rows always, so that they do not come and go.)
	if (g_fg_test.load(std::memory_order_relaxed) != 0 && g_dlssg_asked.load() != 0)
	{
		rows[count++] = {NAME_BASE, whole(g_fps_game.load()), false};
		rows[count++] = {NAME_GEN, presents, false};
	}
	else if (on && g_extra_fps.load() > 0 && g_over_showing.load())
	{
		rows[count++] = {NAME_BASE, presents, false};
		rows[count++] = {NAME_SHOWN, whole(g_fps_shown.load()), false};
	}
	else
		rows[count++] = {NAME_FPS, presents, false};
	const float delay = g_osd_game_ms.load(), warp = g_osd_warp_ms.load();
	const uint64_t warped_at = g_osd_warp_at_us.load();
	const bool warping = on && warped_at != 0 && now_us() - warped_at < 1500000;
	rows[count++] = {NAME_LATENCY, delay > 0 ? whole(warping ? warp : delay) : -1, true};
	return count;
}
static int big_height(int count)
{
	return BIG_PAD_Y * 2 + count * g_big.row + 4;
}
// Each piece and where its top left corner goes: the word on the left, the number's digits up to a line on the right,
// "ms" after that line.
template <class Put>
static void big_compose(const BigRow *rows, int count, Put &&put)
{
	const int right = g_big.width - BIG_PAD_X - g_big.ms.w - BIG_UNIT_GAP;
	for (int i = 0; i < count; i++)
	{
		const int y = BIG_PAD_Y + i * g_big.row, word_y = y + g_big.value_ascent - g_big.name_ascent;
		put(g_big.names[rows[i].name], BIG_PAD_X, word_y);
		if (rows[i].value < 0)
		{
			put(g_big.dash, right - 2 * g_big.cell, y);
			put(g_big.dash, right - g_big.cell, y);
		}
		else
		{
			int value = std::min(rows[i].value, 9999), x = right;
			do
			{
				x -= g_big.cell;
				put(g_big.digit[value % 10], x, y);
				value /= 10;
			} while (value != 0);
		}
		if (rows[i].unit)
			put(g_big.ms, right + BIG_UNIT_GAP, word_y);
	}
}

struct Screen
{
	HWND window = nullptr;
	ComPtr<IDXGISwapChain3> chain;
	ComPtr<ID3D12Resource> buffers[3], output, label;
	uint32_t *label_map = nullptr;
	// What is written in it, and how much of it that takes (none: nothing is shown).
	wchar_t label_text[160] = {};
	UINT label_size[2] = {};
	bool label_big = false;
	uint32_t width = 0, height = 0;
	DXGI_FORMAT format = DXGI_FORMAT_UNKNOWN;
	bool tearing = false, visible = false, failed = false;
	RECT at = {};
};

static LRESULT CALLBACK over_proc(HWND window, UINT message, WPARAM first, LPARAM second)
{
	// (Never the window the mouse or the keys go to.)
	if (message == WM_NCHITTEST)
		return HTTRANSPARENT;
	if (message == WM_MOUSEACTIVATE)
		return MA_NOACTIVATE;
	return DefWindowProcW(window, message, first, second);
}

// Windows' own DXGI (the game's folder has ReShade under that name).
static ComPtr<IDXGIFactory2> windows_factory()
{
	wchar_t path[MAX_PATH + 16] = {};
	const UINT length = GetSystemDirectoryW(path, MAX_PATH);
	if (length == 0 || length >= MAX_PATH)
		return nullptr;
	wcscat_s(path, L"\\dxgi.dll");
	const HMODULE dxgi = LoadLibraryW(path);
	const auto make = dxgi != nullptr ? reinterpret_cast<HRESULT(WINAPI *)(UINT, REFIID, void **)>(GetProcAddress(dxgi, "CreateDXGIFactory2")) : nullptr;
	ComPtr<IDXGIFactory2> factory;
	if (make == nullptr || FAILED(make(0, IID_PPV_ARGS(&factory))))
		return nullptr;
	return factory;
}

// (Only while the card has nothing of the layer's in hand: it copies from this buffer.)
static void label_write(Screen &screen, int base, int shown)
{
	if (screen.label_map == nullptr)
		return;
	const bool ten = screen.format == DXGI_FORMAT_R10G10B10A2_UNORM;
	const auto stored = [ten](uint32_t red, uint32_t green, uint32_t blue) {
		return ten ? (red * 720 / 255) | ((green * 720 / 255) << 10) | ((blue * 720 / 255) << 20) | 0xC0000000u : red | (green << 8) | (blue << 16) | 0xFF000000u;
	};
	wchar_t all[160];
	if (g_osd_big.load(std::memory_order_relaxed) && big_ready())
	{
		BigRow rows[3];
		const int count = big_rows(rows);
		swprintf_s(all, L"B|%d|%d:%d|%d:%d|%d:%d", count, rows[0].name, rows[0].value, rows[1].name, rows[1].value, rows[2].name, rows[2].value);
		if (wcscmp(all, screen.label_text) == 0)
			return;
		static std::vector<uint32_t> canvas(LABEL_WIDTH * LABEL_HEIGHT);
		std::fill(canvas.begin(), canvas.end(), 0xFF000000u);
		big_compose(rows, count, [](const Piece &piece, int x, int y) {
			const int wide = std::min(piece.w, static_cast<int>(LABEL_WIDTH) - x);
			for (int row = 0; row < piece.h && x >= 0 && wide > 0; row++)
				if (y + row >= 0 && y + row < static_cast<int>(LABEL_HEIGHT))
					memcpy(&canvas[(y + row) * LABEL_WIDTH + x], &g_big.pixels[(piece.y + row) * ATLAS_WIDTH + piece.x], static_cast<size_t>(wide) * 4);
		});
		for (UINT i = 0; i < LABEL_WIDTH * LABEL_HEIGHT; i++)
			screen.label_map[i] = stored(canvas[i] & 255, (canvas[i] >> 8) & 255, (canvas[i] >> 16) & 255);
		wcscpy_s(screen.label_text, all);
		screen.label_big = true;
		screen.label_size[0] = static_cast<UINT>(g_big.width);
		screen.label_size[1] = std::min<UINT>(LABEL_HEIGHT, static_cast<UINT>(big_height(count)));
		return;
	}
	const bool hidden = g_osd_hide.load(std::memory_order_relaxed);
	swprintf_s(all, L"S|%d|%d|%d", hidden ? 1 : 0, base, shown);
	if (wcscmp(all, screen.label_text) == 0)
		return;
	static HDC dc = nullptr;
	static uint32_t *bits = nullptr;
	static bool tried = false;
	if (!tried)
	{
		tried = true;
		dc = CreateCompatibleDC(nullptr);
		BITMAPINFO info = {};
		info.bmiHeader.biSize = sizeof(info.bmiHeader);
		info.bmiHeader.biWidth = LABEL_SMALL_WIDTH;
		info.bmiHeader.biHeight = -static_cast<LONG>(LABEL_SMALL_HEIGHT);
		info.bmiHeader.biPlanes = 1;
		info.bmiHeader.biBitCount = 32;
		info.bmiHeader.biCompression = BI_RGB;
		void *memory = nullptr;
		const HBITMAP bitmap = dc != nullptr ? CreateDIBSection(dc, &info, DIB_RGB_COLORS, &memory, nullptr, 0) : nullptr;
		if (bitmap != nullptr)
		{
			bits = static_cast<uint32_t *>(memory);
			SelectObject(dc, bitmap);
			if (const HFONT font = CreateFontW(-19, 0, 0, 0, FW_BOLD, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
					ANTIALIASED_QUALITY, FIXED_PITCH | FF_MODERN, L"Consolas"))
				SelectObject(dc, font);
			SetBkMode(dc, TRANSPARENT);
			SetTextColor(dc, RGB(255, 255, 255));
		}
	}
	if (bits == nullptr)
		return;
	wcscpy_s(screen.label_text, all);
	screen.label_big = false;
	screen.label_size[0] = hidden ? 0 : LABEL_SMALL_WIDTH;
	screen.label_size[1] = hidden ? 0 : LABEL_SMALL_HEIGHT;
	if (hidden)
		return;
	memset(bits, 0, LABEL_SMALL_WIDTH * LABEL_SMALL_HEIGHT * 4);
	wchar_t text[48];
	int length = swprintf_s(text, L"Base fps   %4d", base);
	TextOutW(dc, 10, 3, text, length);
	length = swprintf_s(text, L"Shown fps  %4d", shown);
	TextOutW(dc, 10, 25, text, length);
	GdiFlush();
	for (UINT y = 0; y < LABEL_SMALL_HEIGHT; y++)
		for (UINT x = 0; x < LABEL_SMALL_WIDTH; x++)
		{
			const uint32_t one = bits[y * LABEL_SMALL_WIDTH + x];
			screen.label_map[y * LABEL_WIDTH + x] = stored((one >> 16) & 255, (one >> 8) & 255, one & 255);
		}
}

// A window over the game's and a swap chain in it, for pictures of this size. (The add-on's own thread.)
static bool screen_make(Screen &screen, const Taken &like, HANDLE done)
{
	if (screen.failed)
		return false;
	if (screen.chain != nullptr && screen.width == like.width && screen.height == like.height && screen.format == like.format)
		return true;
	if (like.format != DXGI_FORMAT_R8G8B8A8_UNORM && like.format != DXGI_FORMAT_R10G10B10A2_UNORM)
	{
		say("Frame Warp extra: pictures of format %u are not shown on a layer of the add-on's own here; none", static_cast<uint32_t>(like.format));
		screen.failed = true;
		return false;
	}
	// (Nothing of the one before still with the card.)
	const uint64_t sent = g_over_sent.load();
	if (g_over_fence->GetCompletedValue() < sent && SUCCEEDED(g_over_fence->SetEventOnCompletion(sent, done)))
		WaitForSingleObject(done, 2000);
	for (ComPtr<ID3D12Resource> &buffer : screen.buffers)
		buffer.Reset();
	screen.chain.Reset();
	screen.output.Reset();
	screen.label.Reset();
	screen.label_map = nullptr;
	screen.label_text[0] = 0;
	screen.label_size[0] = screen.label_size[1] = 0;
	screen.failed = true;
	if (screen.window == nullptr)
	{
		WNDCLASSEXW kind = {sizeof(kind)};
		kind.lpfnWndProc = over_proc;
		kind.hInstance = GetModuleHandleW(nullptr);
		kind.lpszClassName = L"FrameWarpLayer";
		RegisterClassExW(&kind);
		screen.window = CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
			kind.lpszClassName, L"", WS_POPUP, 0, 0, 64, 64, nullptr, nullptr, kind.hInstance, nullptr);
		if (screen.window == nullptr)
		{
			say("Frame Warp extra: no window for the add-on's own layer (error %lu)", GetLastError());
			return false;
		}
		SetLayeredWindowAttributes(screen.window, 0, 255, LWA_ALPHA);
		g_over_window.store(screen.window);
	}
	const ComPtr<IDXGIFactory2> factory = windows_factory();
	if (factory == nullptr)
	{
		say("Frame Warp extra: Windows' DXGI could not be reached");
		return false;
	}
	BOOL tearing = FALSE;
	ComPtr<IDXGIFactory5> newer;
	screen.tearing = SUCCEEDED(factory.As(&newer)) && SUCCEEDED(newer->CheckFeatureSupport(DXGI_FEATURE_PRESENT_ALLOW_TEARING, &tearing, sizeof(tearing))) && tearing;
	DXGI_SWAP_CHAIN_DESC1 desc = {};
	desc.Width = like.width;
	desc.Height = like.height;
	desc.Format = like.format;
	desc.SampleDesc.Count = 1;
	desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
	desc.BufferCount = 3;
	desc.Scaling = DXGI_SCALING_STRETCH;
	desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
	desc.AlphaMode = DXGI_ALPHA_MODE_IGNORE;
	desc.Flags = screen.tearing ? DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING : 0;
	ComPtr<IDXGISwapChain1> chain;
	const HRESULT made = factory->CreateSwapChainForHwnd(g_over_queue.Get(), screen.window, &desc, nullptr, nullptr, &chain);
	if (FAILED(made) || FAILED(chain.As(&screen.chain)))
	{
		say("Frame Warp extra: no swap chain for the add-on's own layer (0x%08lX)", static_cast<unsigned long>(made));
		return false;
	}
	factory->MakeWindowAssociation(screen.window, DXGI_MWA_NO_WINDOW_CHANGES | DXGI_MWA_NO_ALT_ENTER);
	for (UINT i = 0; i < 3; i++)
		if (FAILED(screen.chain->GetBuffer(i, IID_PPV_ARGS(&screen.buffers[i]))))
			return false;
	screen.output = texture(like.format, like.width, like.height, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
	if (screen.output == nullptr)
		return false;
	{
		// (The two numbers: without them the layer still works.)
		D3D12_HEAP_PROPERTIES heap = {};
		heap.Type = D3D12_HEAP_TYPE_UPLOAD;
		D3D12_RESOURCE_DESC buffer = {};
		buffer.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
		buffer.Width = LABEL_WIDTH * LABEL_HEIGHT * 4;
		buffer.Height = 1;
		buffer.DepthOrArraySize = 1;
		buffer.MipLevels = 1;
		buffer.SampleDesc.Count = 1;
		buffer.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
		void *map = nullptr;
		if (SUCCEEDED(g_device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &buffer, D3D12_RESOURCE_STATE_GENERIC_READ, nullptr, IID_PPV_ARGS(&screen.label))) &&
			SUCCEEDED(screen.label->Map(0, nullptr, &map)))
			screen.label_map = static_cast<uint32_t *>(map);
		else
			screen.label.Reset();
	}
	screen.width = like.width;
	screen.height = like.height;
	screen.format = like.format;
	screen.failed = false;
	say("Frame Warp extra: the add-on's own layer over the game's window: %ux%u, format %u, %s", like.width, like.height, static_cast<uint32_t>(like.format),
		screen.tearing ? "presented without waiting for the screen" : "tearing not allowed here");
	return true;
}

// One frame of the add-on's own: the frame taken, warped to where the mouse points now (or as it is), and shown.
// False if there is nothing new to show. (The add-on's own thread.)
static bool over_draw(Screen &screen, Taken &taken, bool fresh, uint64_t now, float *last, uint64_t &sent_us, int test)
{
	// (The test: see g_layer_test.)
	const bool work = taken.warp && (fresh || test != 2), show = fresh || test != 1;
	std::lock_guard<std::mutex> hold(g_ngx_lock);
	if (taken.epoch != g_epoch.load())
		return false;
	Own &own = *g_extra_own;
	if (taken.warp)
	{
		EnterCriticalSection(&g_late_lock);
		copy_aim(own, taken.aim);
		own.extra = true;
		memcpy(own.map, taken.both, sizeof(taken.both));
		aim_again(own, now);
		float both[32];
		memcpy(both, own.map, sizeof(both));
		LeaveCriticalSection(&g_late_lock);
		const bool same = memcmp(both, last, sizeof(both)) == 0;
		memcpy(last, both, sizeof(both));
		if (same && !fresh)
		{
			// (The picture on the screen is the one this would have been: counted as shown for the counter, as a game counts a frame that is the same as its last.)
			g_over.same++;
			g_over.presents++;
			return false;
		}
	}
	else if (!fresh)
	{
		g_over.presents++;
		return false;
	}
	if (FAILED(g_extra_allocator->Reset()) || FAILED(g_extra_list->Reset(g_extra_allocator.Get(), nullptr)))
	{
		g_over.failed++;
		return false;
	}
	ID3D12GraphicsCommandList *list = g_extra_list.Get();
	ID3D12Resource *const back = screen.buffers[screen.chain->GetCurrentBackBufferIndex() % 3].Get();
	label_write(screen, static_cast<int>(g_fps_base.load() + 0.5f), static_cast<int>(g_fps_shown.load() + 0.5f));
	D3D12_RESOURCE_BARRIER barriers[2];
	bool warped = false;
	if (work)
	{
		WarpInputs in = taken.in;
		in.output = screen.output.Get();
		in.renderedWorldToView = taken.rendered;
		in.targetWorldToView = taken.aimed;
		in.renderedViewToClip = in.targetViewToClip = taken.view_to_clip;
		in.matrixBuffer = own.buffer.Get();
		barriers[0] = transition(screen.output.Get(), REST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
		list->ResourceBarrier(1, barriers);
		warped = g_warp.evaluate(list, in);
		barriers[0] = transition(screen.output.Get(), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, warped ? D3D12_RESOURCE_STATE_COPY_SOURCE : REST);
		list->ResourceBarrier(1, barriers);
		if (!warped)
			g_over.failed++;
	}
	// (A frame that is not warped, or could not be: as the game made it. In the test: the last warp once more.)
	ID3D12Resource *const from = warped || (taken.warp && !work) ? screen.output.Get() : taken.colour.Get();
	if (show)
	{
		barriers[0] = transition(back, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_COPY_DEST);
		barriers[1] = transition(from, REST, D3D12_RESOURCE_STATE_COPY_SOURCE);
		list->ResourceBarrier(warped ? 1 : 2, barriers);
		list->CopyResource(back, from);
		if (screen.label_map != nullptr && screen.label_size[0] != 0 && screen.width >= LABEL_WIDTH + 64 && screen.height >= LABEL_HEIGHT + 64)
		{
			D3D12_TEXTURE_COPY_LOCATION to = {}, source = {};
			to.pResource = back;
			to.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
			source.pResource = screen.label.Get();
			source.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
			source.PlacedFootprint.Footprint.Format = screen.format;
			source.PlacedFootprint.Footprint.Width = screen.label_size[0];
			source.PlacedFootprint.Footprint.Height = screen.label_size[1];
			source.PlacedFootprint.Footprint.Depth = 1;
			source.PlacedFootprint.Footprint.RowPitch = LABEL_WIDTH * 4;
			// (The small one in the middle of the top; the big one in the top left corner, where ReShade draws it on the game's own frames.)
			list->CopyTextureRegion(&to, screen.label_big ? 24 : (screen.width - screen.label_size[0]) / 2, screen.label_big ? 24 : 8, 0, &source, nullptr);
		}
		barriers[0] = transition(back, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PRESENT);
		barriers[1] = transition(from, D3D12_RESOURCE_STATE_COPY_SOURCE, REST);
		list->ResourceBarrier(2, barriers);
	}
	else if (warped)
	{
		barriers[0] = transition(screen.output.Get(), D3D12_RESOURCE_STATE_COPY_SOURCE, REST);
		list->ResourceBarrier(1, barriers);
	}
	if (FAILED(list->Close()))
	{
		g_over.failed++;
		return false;
	}
	ID3D12CommandList *lists[] = {g_extra_inside};
	sent_us = now_us();
	g_over_queue->ExecuteCommandLists(1, lists);
	const uint64_t sent = g_over_sent.load() + 1;
	g_over_queue->Signal(g_over_fence.Get(), sent);
	g_over_sent.store(sent);
	if (!show)
	{
		g_over.unseen++;
		return true;
	}
	if (taken.warp && !work)
		g_over.again++;
	const HRESULT presented = screen.chain->Present(0, screen.tearing ? DXGI_PRESENT_ALLOW_TEARING : 0);
	const uint64_t took = now_us() - sent_us;
	if (took > g_over.present_most_us.load())
		g_over.present_most_us = took;
	if (FAILED(presented))
	{
		say("Frame Warp extra: presenting on the add-on's own layer failed (0x%08lX); no more of it", static_cast<unsigned long>(presented));
		screen.failed = true;
		return false;
	}
	g_over.shown++;
	g_over.presents++;
	(warped ? g_over.warped : g_over.plain)++;
	return true;
}

static void sleep_until(HANDLE timer, uint64_t due)
{
	uint64_t now = now_us();
	if (due > now + 400 && timer != nullptr)
	{
		LARGE_INTEGER wait;
		wait.QuadPart = -static_cast<LONGLONG>((due - now - 250) * 10);
		if (SetWaitableTimer(timer, &wait, 0, nullptr, nullptr, FALSE))
			WaitForSingleObject(timer, 200);
	}
	while (now_us() < due)
		YieldProcessor();
}

static DWORD WINAPI over_thread(void *)
{
	SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
	const HANDLE timer = CreateWaitableTimerExW(nullptr, nullptr, 0x00000002 /* high resolution */, TIMER_ALL_ACCESS);
	const HANDLE done = CreateEventW(nullptr, FALSE, FALSE, nullptr);
	Screen screen;
	Taken taken;
	bool have = false, fresh = false;
	uint64_t taken_us = 0, next = 0, placed_us = 0;
	int placed_test = 0;
	float last[32] = {};
	const auto hide = [&screen]() {
		g_over_showing.store(false);
		if (screen.visible)
			ShowWindow(screen.window, SW_HIDE);
		screen.visible = false;
	};
	for (;;)
	{
		MSG message;
		while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE))
			DispatchMessageW(&message);
		const char *const breaker = g_extra_fps.load() > 0 ? layer_breaker() : nullptr;
		static const char *said_breaker = nullptr;
		if (breaker != nullptr && breaker != said_breaker)
			say("Frame Warp extra: %s is hooked into the game: no extra frames, the game would crash", breaker);
		said_breaker = breaker;
		const bool looking = g_freeze.load(std::memory_order_relaxed) || g_zoom_out.load(std::memory_order_relaxed) > 0.5f || g_black.load(std::memory_order_relaxed);
		const int fps = breaker != nullptr || looking || g_fg_test.load(std::memory_order_relaxed) != 0 ? 0 : g_extra_fps.load();
		const HWND game = g_game_window.load();
		// Only over the game while it is played: not off, not behind another window, not with ReShade's menu open (that is drawn on the game's own frames).
		if (fps <= 0 || done == nullptr || !g_on.load() || g_gave_up.load() || g_menu_open.load() || game == nullptr || GetForegroundWindow() != GetAncestor(game, GA_ROOT) ||
			IsIconic(game) || screen.failed)
		{
			hide();
			{
				std::lock_guard<std::mutex> hold(g_taken_lock);
				g_queue_of_taken.clear();
			}
			if (have)
				taken = Taken{};
			have = fresh = false;
			Sleep(20);
			continue;
		}
		uint64_t now = now_us();
		// The game's newest frame that the card has finished.
		{
			std::lock_guard<std::mutex> hold(g_taken_lock);
			while (!g_queue_of_taken.empty() && g_queue_of_taken.front().fence->GetCompletedValue() >= g_queue_of_taken.front().ready)
			{
				if (fresh)
					g_over.dropped++;
				taken = std::move(g_queue_of_taken.front());
				g_queue_of_taken.pop_front();
				have = fresh = true;
				taken_us = now;
				g_over.taken++;
				const uint64_t age = now - std::min(now, taken.at_us);
				g_over.age_sum_us += age;
				if (age > g_over.age_most_us.load())
					g_over.age_most_us = age;
			}
			while (g_queue_of_taken.size() > 8)
			{
				g_queue_of_taken.pop_front();
				g_over.dropped++;
			}
		}
		if (have && taken.epoch != g_epoch.load())
		{
			taken = Taken{};
			have = fresh = false;
		}
		// None for a while (the game is loading, or stopped): the game's own window is seen again.
		if (!have || now - taken_us > 150000)
		{
			hide();
			sleep_until(timer, now + 1000);
			continue;
		}
		if (!over_objects() || !screen_make(screen, taken, done))
		{
			hide();
			Sleep(50);
			continue;
		}
		const int test = g_layer_test.load();
		if (test != placed_test)
		{
			placed_test = test;
			placed_us = 0;
		}
		if (now - placed_us > 250000)
		{
			placed_us = now;
			RECT inside = {};
			POINT corner = {};
			if (GetClientRect(game, &inside) && ClientToScreen(game, &corner) && inside.right > 0 && inside.bottom > 0)
			{
				RECT at = {corner.x, corner.y, corner.x + inside.right, corner.y + inside.bottom};
				// (The test: a small square in the corner.)
				if (test == 5)
				{
					at.right = at.left + 32;
					at.bottom = at.top + 32;
				}
				// (Leaving the bottom row of the game's window uncovered was tried: measured, it changes nothing.)
				if (memcmp(&at, &screen.at, sizeof(at)) != 0)
				{
					screen.at = at;
					SetWindowPos(screen.window, HWND_TOPMOST, at.left, at.top, at.right - at.left, at.bottom - at.top, SWP_NOACTIVATE);
				}
			}
		}
		// The card first finishes the one before: the game's own work is not held up by a pile of these.
		uint64_t sent = g_over_sent.load();
		if (g_over_fence->GetCompletedValue() < sent)
		{
			ResetEvent(done);
			if (SUCCEEDED(g_over_fence->SetEventOnCompletion(sent, done)))
				WaitForSingleObject(done, 4);
			if (g_over_fence->GetCompletedValue() < sent)
			{
				g_over.busy++;
				continue;
			}
			now = now_us();
		}
		if (next < now)
			next = now;
		uint64_t sent_us = 0;
		const bool no_limit = fps > EXTRA_MOST;
		const uint64_t period = no_limit ? 0 : 1000000ull / static_cast<uint64_t>(fps);
		bool drew = false;
		if ((fresh || test != 3) && over_draw(screen, taken, fresh, now, last, sent_us, test))
		{
			drew = true;
			fresh = false;
			sent = g_over_sent.load();
			ResetEvent(done);
			// (Seen only once its first picture is there.)
			const DWORD patience = !screen.visible ? 100 : static_cast<DWORD>(std::max<uint64_t>(period / 1000, 1));
			if (SUCCEEDED(g_over_fence->SetEventOnCompletion(sent, done)) && WaitForSingleObject(done, patience) == WAIT_OBJECT_0)
			{
				const uint64_t lag = now_us() - sent_us;
				g_over.timed++;
				g_over.lag_sum_us += lag;
				if (lag > g_over.lag_most_us.load())
					g_over.lag_most_us = lag;
			}
			if (test == 6 && screen.visible)
			{
				ShowWindow(screen.window, SW_HIDE);
				screen.visible = false;
			}
			if (test != 6 && !screen.visible)
			{
				SetWindowPos(screen.window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
				screen.visible = true;
			}
			// (The game's own window is seen in these two tests: its frames are warped as without the layer.)
			g_over_showing.store(test != 5 && test != 6);
		}
		if (no_limit)
		{
			// (No wait between them: the wait above, for the card to have the one before done, is the only one.)
			next = 0;
			if (!drew)
				sleep_until(timer, now_us() + 500);
			continue;
		}
		next += period;
		sleep_until(timer, next);
	}
}

// Nothing of ours names the swap chain's buffers or the picture's textures any more.
static void forget_picture()
{
	// (None of the add-on's own frames under way, and none more of this picture: NVIDIA's runtime is let go of below.)
	std::lock_guard<std::mutex> hold(g_ngx_lock);
	g_epoch++;
	{
		std::lock_guard<std::mutex> also(g_taken_lock);
		g_queue_of_taken.clear();
	}
	if (g_over_fence != nullptr && g_over_fence->GetCompletedValue() < g_over_sent.load() && g_done != nullptr &&
		SUCCEEDED(g_over_fence->SetEventOnCompletion(g_over_sent.load(), g_done)))
		WaitForSingleObject(g_done, 2000);
	if (g_plain_fence != nullptr && g_plain_fence->GetCompletedValue() < g_plain_sent && g_done != nullptr &&
		SUCCEEDED(g_plain_fence->SetEventOnCompletion(g_plain_sent, g_done)))
		WaitForSingleObject(g_done, 2000);
	open_gate(g_gates);
	wait_for(g_sent);
	g_warp.releaseFeature();
	g_colour.Reset();
	g_output.Reset();
	g_cover.Reset();
	g_fg_apart.Reset();
	g_fg_cover.Reset();
	g_fg_scene.Reset();
	g_fg_like[0] = g_fg_like[1] = g_fg_like[2] = 0;
	g_fg_apart_of = 0xFFFFFFFFu;
	g_frozen = Frozen{};
	g_codes.Reset();
	g_look.Reset();
	g_look_like[0] = g_look_like[1] = g_look_like[2] = 0;
	g_codes_filled = false;
	for (int i = 0; i < 2; i++)
	{
		g_colour_before[i].Reset();
		g_cover_before[i].Reset();
	}
	memset(g_picture_like, 0, sizeof(g_picture_like));
}

// ReShade tells of each list made through its device: ours is the one made
// while the flag is up.
static void on_init_command_list(reshade::api::command_list *list)
{
	if (t_making_list)
		g_list_inside = reinterpret_cast<ID3D12CommandList *>(list->get_native());
	if (t_making_extra)
		g_extra_inside = reinterpret_cast<ID3D12CommandList *>(list->get_native());
	if (t_making_plain)
		g_plain_inside = reinterpret_cast<ID3D12CommandList *>(list->get_native());
}

static bool own_objects()
{
	if (g_list != nullptr)
		return g_done != nullptr;
	EnterCriticalSection(&g_lock);
	g_list_device = g_game_device;
	LeaveCriticalSection(&g_lock);
	// (Not known before the game has evaluated DLSS once.)
	if (g_list_device == nullptr)
		return false;
	ID3D12Device *device = g_list_device.Get();
	if (FAILED(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&g_fence))) ||
		FAILED(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&g_gate))))
		return false;
	for (Own &own : g_own)
	{
		if (FAILED(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&own.allocator))))
			return false;
		D3D12_HEAP_PROPERTIES heap = {};
		heap.Type = D3D12_HEAP_TYPE_UPLOAD;
		D3D12_RESOURCE_DESC desc = {};
		desc.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
		desc.Width = 256;
		desc.Height = 1;
		desc.DepthOrArraySize = 1;
		desc.MipLevels = 1;
		desc.SampleDesc.Count = 1;
		desc.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
		void *map = nullptr;
		if (FAILED(device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, nullptr,
				IID_PPV_ARGS(&own.buffer))) ||
			FAILED(own.buffer->Map(0, nullptr, &map)))
			return false;
		own.map = static_cast<float *>(map);
	}
	t_making_list = true;
	const HRESULT made = device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, g_own[0].allocator.Get(), nullptr, IID_PPV_ARGS(&g_list));
	t_making_list = false;
	if (FAILED(made))
		return false;
	g_list->Close();
	// (No word from ReShade: the list is not wrapped.)
	if (g_list_inside == nullptr)
		g_list_inside = g_list.Get();
	say("Frame Warp: its command list was made through the game's device (%s the card's own device; the list %s wrapped)",
		device == g_device ? "which is" : "a wrapper of", g_list_inside == static_cast<ID3D12CommandList *>(g_list.Get()) ? "is not" : "is");
	g_done = CreateEventW(nullptr, FALSE, FALSE, nullptr);
	g_sent_event = CreateEventW(nullptr, FALSE, FALSE, nullptr);
	if (g_sent_event != nullptr)
		if (const HANDLE thread = CreateThread(nullptr, 0, watch_the_card, nullptr, 0, nullptr))
			CloseHandle(thread);
	return g_done != nullptr;
}

static void line(uint64_t presents)
{
	const uint64_t now = now_us();
	if (now - g_last_line_us < 5000000)
		return;
	const double seconds = (now - g_last_line_us) / 1e6;
	Axis axis[2];
	Checks checks[2];
	EnterCriticalSection(&g_lock);
	memcpy(axis, g_axis, sizeof(axis));
	memcpy(checks, g_checks, sizeof(checks));
	g_checks[0] = g_checks[1] = Checks{};
	const Built built = g_built;
	g_built = Built{};
	const Placed placed = g_placed;
	g_placed = Placed{};
	const Ahead ahead = g_ahead;
	g_ahead = Ahead{};
	const Stood stood = g_stood;
	g_stood = Stood{};
	LeaveCriticalSection(&g_lock);
	const double deg = 57.29577951308232;
	const Stats s = g_stats;
	const uint64_t lag_count = g_lag_count.exchange(0), behind = g_behind_sum.exchange(0), late_count = g_late_count.exchange(0);
	const double late_sum = static_cast<double>(g_late_sum_us.exchange(0));
	const double lag_sum = static_cast<double>(g_lag_sum_us.exchange(0)), lag_most = static_cast<double>(g_lag_most_us.exchange(0));
	if (g_cameras.exchange(0) != 0 || s.warped != 0)
		say("Frame Warp %s: %.0f frames a second; warped %llu (by %.2f degrees on average, at most %.2f, with mouse motion %.1f ms newer than the "
			"frame's own); not warped: %llu the mouse still, %llu the mouse not trusted to turn the camera, %llu no camera or frame, %llu no depth, "
			"%llu too far, %llu failed, %llu switched off; a count turns the camera %.5f degrees sideways (%s, trust %d of %d) and %.5f up and down "
			"(%s, trust %d of %d); the game's next camera was foretold %llu times sideways (%llu missed, off by %.4f degrees on average, at most "
			"%.3f) and %llu times up and down (%llu missed, off by %.4f, at most %.3f); the camera built from the measures was %.4f degrees "
			"from the game's next on average (at most %.3f, %llu frames); %llu depth copies; the card had each warp finished %.1f ms after it was "
			"aimed (at most %.1f, %llu timed), with %.2f earlier warps still unfinished when it was handed over; the mouse was the add-on's own "
			"for %llu presents (%.1f reports newer than the game had read; %llu reports passed on to the game, %llu kept back, %s); on screen: "
			"%.1f ms as the game made it, %.1f ms warped; aimed again when the card got to the warp for %llu of them, %.1f ms after the "
			"hand-over (%llu gates opened late); the HUD was left out of the warp for %llu (%llu copies of the game's layers)",
			g_gave_up.load() ? "gave up" : (g_on.load() ? "on" : "off"), (presents - g_last_presents) / seconds, s.warped,
			s.warped != 0 ? s.angle_sum / s.warped * deg : 0.0, s.angle_most * deg, s.warped != 0 ? s.age_sum_ms / s.warped : 0.0, s.still, s.untold,
			s.no_camera, s.no_depth, s.cut, s.failed, s.off, axis[0].per_count * deg, axis[0].known ? "measured" : "not known yet", axis[0].trust,
			TRUST_MOST, axis[1].per_count * deg, axis[1].known ? "measured" : "not known yet", axis[1].trust, TRUST_MOST, checks[0].told,
			checks[0].missed, checks[0].told != 0 ? checks[0].off_sum / checks[0].told * deg : 0.0, checks[0].off_most * deg, checks[1].told,
			checks[1].missed, checks[1].told != 0 ? checks[1].off_sum / checks[1].told * deg : 0.0, checks[1].off_most * deg,
			built.count != 0 ? built.off_sum / built.count * deg : 0.0, built.off_most * deg, built.count, g_depth_copies.exchange(0),
			lag_count != 0 ? lag_sum / 1e3 / lag_count : 0.0, lag_most / 1e3, lag_count, s.warped != 0 ? static_cast<double>(behind) / s.warped : 0.0,
			s.fresh, s.fresh != 0 ? static_cast<double>(s.fresh_reports) / s.fresh : 0.0, g_passed_on.exchange(0), g_kept_back.exchange(0),
			g_taken.load() ? "arriving at the add-on first" : "as the game reads it", g_osd_game_ms.load(), g_osd_warp_ms.load(), late_count,
			late_count != 0 ? late_sum / 1e3 / late_count : 0.0, g_gates_forced.exchange(0), s.hud, g_layer_copies.exchange(0));
	if (s.warped != 0 || placed.count != 0)
		say("Frame Warp motion: the camera's place was in the warp for %llu frames (%.1f cm on average, at most %.1f); the gun's mask was given "
			"for %llu; the game's own matrix to the frame before against the one built here: %llu frames, %.2f pixels apart on average (at most "
			"%.2f; %.2f without the camera's place; the camera went %.1f cm a frame; agreement %d of %d, in the warp from %d)",
			s.walked, s.walked != 0 ? s.walk_sum / s.walked * 100 : 0.0, s.walk_most * 100, s.masked, placed.count,
			placed.count != 0 ? placed.off_sum / placed.count : 0.0, placed.off_most, placed.count != 0 ? placed.without_sum / placed.count : 0.0,
			placed.count != 0 ? placed.step_sum / placed.count * 100 : 0.0, g_place_score.load(), PLACE_MOST, PLACE_ON);
	if (g_fg_test.load() != 0)
	{
		const uint64_t first = g_fg.first.exchange(0), again = g_fg.again.exchange(0);
		const double gap_sum = static_cast<double>(g_fg.gap_sum_us.exchange(0)), gap_most = static_cast<double>(g_fg.gap_most_us.exchange(0));
		uint32_t sizes[8];
		for (int i = 0; i < 8; i++)
			sizes[i] = g_fg_sizes[i].exchange(0);
		say("Frame Warp frame generation: of the game's frames, %u were shown as 1 picture, %u as 2, %u as 3, %u as 4, %u as 5, %u as 6 and %u as more; "
			"asked for: %d pictures to a frame (0: what the game asks), at most %u; the HUD was left where it is on %llu pictures frame generation made; "
			"%llu pictures came while that number did not hold, and none of those was taken for the game's own",
			sizes[1], sizes[2], sizes[3], sizes[4], sizes[5], sizes[6], sizes[7], g_fg_mult.load(), g_fg_most.load() + 1, g_fg.unhud.exchange(0), g_fg.unsure.exchange(0));
		say("Frame Warp frame generation: experiment %d, a frame %.2f ms (the game asks for mode %u); %llu presents were the first of one of the game's frames "
			"(thread %u) and %llu were the same frame again (thread %u), %.2f ms after the first on average (at most %.2f); warped: %llu "
			"pictures that frame generation made and %llu of the game's own",
			g_fg_test.load(), g_fg_frame_us / 1000.0, g_dlssg_asked.load(), first, g_fg.first_thread.load(), again, g_fg.again_thread.load(),
			again != 0 ? gap_sum / again / 1000.0 : 0.0, gap_most / 1000.0, g_fg.warped.exchange(0), g_fg.warped_real.exchange(0));
	}
	if (stood.found + stood.lost != 0)
		say("Frame Warp place: of the cameras the game drew with, %llu were found among those handed over by where they stand (%.2f mm from "
			"where Streamline is told on average, at most %.2f) and %llu were not; movement is %s the warp",
			stood.found, stood.found != 0 ? stood.sum / stood.found * 1000 : 0.0, stood.most * 1000, stood.lost,
			g_move.load() ? "in" : "left out of");
	EnterCriticalSection(&g_late_lock);
	const Final final = g_final;
	g_final = Final{};
	LeaveCriticalSection(&g_late_lock);
	if (final.count != 0 && g_set_frame_camera != nullptr)
		say("Frame Warp strips: as the card ran them, %llu warps were by %.2f degrees on average (at most %.2f); had their frames not been drawn "
			"ahead they would have been by %.2f degrees on average (at most %.2f); input delay %d ms",
			final.count, final.sum / final.count * deg, final.most * deg, final.bare_sum / final.count * deg, final.bare_most * deg,
			g_input_delay_ms.load());
	if (ahead.handed != 0 && (ahead.turned != 0 || g_ahead_share.load() > 0))
		say("Frame Warp ahead: the game handed %llu cameras to its frames; %llu were turned ahead (by %.2f degrees on average, at most %.2f; "
			"%.2f of the %.1f ms a frame takes to the screen); of the cameras the game then drew with, %llu were known as handed over and %llu "
			"were not; %llu warps were of frames drawn ahead (by %.2f degrees on average), and the warps themselves were by %.2f degrees on average",
			ahead.handed, ahead.turned, ahead.turned != 0 ? ahead.sum / ahead.turned * deg : 0.0, ahead.most * deg, g_ahead_share.load(),
			g_game_delay_us.load() / 1e3, ahead.found, ahead.lost, s.led, s.led != 0 ? s.lead_sum / s.led * deg : 0.0,
			s.warped != 0 ? s.angle_sum / s.warped * deg : 0.0);
	{
		const uint64_t shown = g_over.shown.exchange(0), warped = g_over.warped.exchange(0), plain = g_over.plain.exchange(0), same = g_over.same.exchange(0),
			busy = g_over.busy.exchange(0), failed = g_over.failed.exchange(0), taken = g_over.taken.exchange(0), dropped = g_over.dropped.exchange(0),
			timed = g_over.timed.exchange(0), sum = g_over.lag_sum_us.exchange(0), most = g_over.lag_most_us.exchange(0), present = g_over.present_most_us.exchange(0),
			unseen = g_over.unseen.exchange(0), again = g_over.again.exchange(0), age = g_over.age_sum_us.exchange(0), oldest = g_over.age_most_us.exchange(0),
			held = g_over.held.exchange(0), held_sum = g_over.held_sum_us.exchange(0);
		if (g_extra_fps.load() > 0 || shown != 0)
			say("Frame Warp extra: %.0f frames a second shown on the add-on's own layer (asked for %d; the layer is %s now) from %.0f of the game's a second "
				"(%.0f presented): %.0f warped to the mouse and %.0f as the game made them; the card had each done %.2f ms after it was handed over (at "
				"most %.2f, %llu timed); handing one over and presenting it took at most %.2f ms; not shown: %llu the aim as it was, %llu the card busy "
				"with the one before, %llu failed, %llu of the game's frames passed over",
				shown / seconds, g_extra_fps.load(), g_over_showing.load() ? "over the game" : "hidden", taken / seconds, (presents - g_last_presents) / seconds,
				warped / seconds, plain / seconds, timed != 0 ? sum / 1e3 / timed : 0.0, most / 1e3, timed, present / 1e3, same, busy, failed, dropped);
		if (taken != 0)
			say("Frame Warp layer: test %d; the card had each of the game's frames whole %.1f ms after its present on average (at most %.1f, %llu frames); "
				"%.0f frames a second shown, %.0f a second warped and not shown, %.0f a second shown again and not warped; "
				"%llu of the game's frames held back, %.1f ms each on average",
				g_layer_test.load(), age / 1e3 / taken, oldest / 1e3, taken, shown / seconds, unseen / seconds, again / seconds,
				held, held != 0 ? held_sum / 1e3 / held : 0.0);
	}
	g_stats = Stats{};
	g_last_line_us = now;
	g_last_presents = presents;
	if (g_trace != nullptr)
	{
		EnterCriticalSection(&g_trace_lock);
		fflush(g_trace);
		LeaveCriticalSection(&g_trace_lock);
	}
}

static void beep(DWORD pitch)
{
	CloseHandle(CreateThread(
		nullptr, 0, [](LPVOID pitch) -> DWORD { Beep(static_cast<DWORD>(reinterpret_cast<uintptr_t>(pitch)), 90); return 0; },
		reinterpret_cast<LPVOID>(static_cast<uintptr_t>(pitch)), 0, nullptr));
}

static void warp_at_present(reshade::api::command_queue *queue, reshade::api::swapchain *swapchain)
{
	const uint64_t presents = g_presents.fetch_add(1, std::memory_order_relaxed) + 1;
	line(presents);

	// F10: on and off.
	static bool held = false;
	const bool down = (GetAsyncKeyState(VK_F10) & 0x8000) != 0;
	if (down && !held)
	{
		DWORD process = 0;
		GetWindowThreadProcessId(GetForegroundWindow(), &process);
		if (process == GetCurrentProcessId())
		{
			const bool on = !g_on.load();
			g_on.store(on);
			beep(on ? 1200 : 500);
			say("Frame Warp switched %s (F10)", on ? "on" : "off");
		}
	}
	held = down;
	// Page Up and Page Down: frames drawn further ahead and less far, a tenth at a time (a higher beep: further).
	static bool held_more = false, held_less = false;
	const bool more = (GetAsyncKeyState(VK_PRIOR) & 0x8000) != 0, less = (GetAsyncKeyState(VK_NEXT) & 0x8000) != 0;
	if (((more && !held_more) || (less && !held_less)) && g_set_frame_camera != nullptr)
	{
		DWORD process = 0;
		GetWindowThreadProcessId(GetForegroundWindow(), &process);
		if (process == GetCurrentProcessId())
		{
			const float step = more && !held_more ? 0.1f : -0.1f;
			set_ahead(std::round((g_ahead_share.load() + step) * 10) / 10);
			beep(static_cast<DWORD>(600 + 400 * g_ahead_share.load()));
		}
	}
	held_more = more;
	held_less = less;

	if (!g_on.load() || g_gave_up.load())
	{
		g_stats.off++;
		return;
	}
	// (The experiment with frame generation: 1, nothing is warped.)
	const int fg = g_dlssg_asked.load() != 0 ? g_fg_test.load(std::memory_order_relaxed) : 0;
	if (fg == 1)
		return;
	reshade::api::device *device = swapchain->get_device();
	if (device->get_api() != reshade::api::device_api::d3d12 || queue == nullptr)
		return;
	g_device = reinterpret_cast<ID3D12Device *>(device->get_native());

	// The frame being presented: its camera, its depth, and how far the mouse has gone since it was simulated.
	const uint32_t index = g_presenting.load(std::memory_order_relaxed);
	const uint64_t now = now_us();
	const int64_t mouse[2] = {g_mouse_x.load(std::memory_order_relaxed), g_mouse_y.load(std::memory_order_relaxed)};
	Frame frame, before;
	ComPtr<ID3D12Resource> depth;
	double per_count[2] = {};
	EnterCriticalSection(&g_lock);
	frame = g_frames[index & 63];
	before = g_frames[(index - 1) & 63];
	if (frame.index == index && frame.depth >= 0)
		depth = g_depth[frame.depth];
	for (int i = 0; i < 2; i++)
		per_count[i] = g_axis[i].known && g_axis[i].trust >= TRUST_ON ? g_axis[i].per_count : 0.0;
	const uint64_t camera_us = frame.index == index && frame.handed != 0 && g_handed_count >= frame.handed && g_handed_count - frame.handed < 16 ?
		g_handed[(frame.handed - 1) % 16].us : 0;
	g_retired.erase(std::remove_if(g_retired.begin(), g_retired.end(), [&](const auto &old) { return old.first <= presents; }), g_retired.end());
	LeaveCriticalSection(&g_lock);

	if (frame.index != index || !frame.has_camera || !frame.has_mouse)
	{
		g_stats.no_camera++;
		return;
	}
	g_osd_trusted.store(per_count[0] != 0 || per_count[1] != 0, std::memory_order_relaxed);
	const bool testing = g_selftest > 0 && depth != nullptr;
	if (testing)
		g_selftest--;
	// (The experiment with frame generation: 2 and 3, this is a picture it made, on the way from the frame before to this one.)
	const bool generated = fg >= 2 && !testing && g_fg_size > 1 && g_fg_place + 1 < g_fg_size && before.index == index - 1 && before.has_camera;
	const uint64_t earlier_us = generated ? fg_earlier_us() : 0;
	const Axes drawn = generated ? partway(before.axes, frame.axes, static_cast<double>(g_fg_place + 1) / g_fg_size) : frame.axes;
	// A look at the warp itself (the menu's Advanced part): a frozen frame is warped in place of the game's, and the
	// aimed camera may see wider than the one the picture was drawn with. Black is switched on with either, and off
	// again after, unless it was set by hand.
	const bool want_frozen = !testing && g_freeze.load(std::memory_order_relaxed);
	if (!want_frozen && g_frozen.have)
		unfreeze();
	const bool frozen = want_frozen && g_frozen.have;
	const float zoom = testing ? 0.0f : g_zoom_out.load(std::memory_order_relaxed);
	const bool looking = want_frozen || zoom > 0.5f;
	{
		static bool looked = false;
		if (looking && !looked && !g_black.load())
		{
			g_black.store(true);
			g_black_auto.store(true);
		}
		if (!looking && looked && g_black_auto.exchange(false))
			g_black.store(false);
		looked = looking;
	}
	const Axes from = frozen ? g_frozen.axes : drawn;
	// (How far back the mouse is looked up at most: see report_to_aim_by.)
	uint64_t floor = frame.game_took, floor_us = 0;
	if (generated && before.has_mouse && before.taken && before.game_took <= frame.game_took && before.simulated_us != 0 &&
		frame.simulated_us >= before.simulated_us)
	{
		floor = before.game_took;
		floor_us = before.simulated_us + (frame.simulated_us - before.simulated_us) * (g_fg_place + 1) / g_fg_size;
	}
	// The mouse since the frame was simulated: as the game has read it, or,
	// from the reader, as it has arrived.
	double counts[2] = {static_cast<double>(mouse[0] - frame.mouse[0]), static_cast<double>(mouse[1] - frame.mouse[1])};
	int64_t base[2] = {};
	bool have_base = false;
	if (frame.taken && g_taken.load(std::memory_order_relaxed))
	{
		const uint64_t newest = g_arrived_count.load(std::memory_order_acquire);
		if (newest >= frame.game_took && newest - floor < ARRIVED - 2)
		{
			const Arrived &then = g_arrived[frame.game_took % ARRIVED], &latest = g_arrived[report_to_aim_by(newest, floor, now, earlier_us, floor_us) % ARRIVED];
			counts[0] = static_cast<double>(latest.sum_x - then.sum_x);
			counts[1] = static_cast<double>(latest.sum_y - then.sum_y);
			base[0] = then.sum_x;
			base[1] = then.sum_y;
			have_base = true;
			g_stats.fresh++;
			g_stats.fresh_reports += newest - frame.game_took;
		}
	}
	// Movement in the warp: the camera is put where the newest camera the game has handed over stands (see g_next).
	// A frame is warped for it while the camera is on its way (a camera stood somewhere else than the one before it in
	// the last 150 ms): the next camera may yet come before the card runs the warp.
	double moved[3] = {};
	bool walking = false;
	if (!testing && !generated && g_move.load(std::memory_order_relaxed) && g_set_frame_camera != nullptr && frame.handed != 0 &&
		g_place_score.load(std::memory_order_relaxed) >= PLACE_ON)
	{
		Next next;
		{
			std::lock_guard<std::mutex> hold(g_next_lock);
			next = g_next;
		}
		if (next.serial > frame.handed)
			stepped(frame.handed_pos, next.pos, moved);
		walking = next.stepped_us != 0 && now - next.stepped_us < 150000;
	}
	if (frozen)
	{
		// (To where the newest camera the game has handed over stands: any distance from where the frame was drawn.)
		moved[0] = moved[1] = moved[2] = 0;
		walking = false;
		Next next;
		{
			std::lock_guard<std::mutex> hold(g_next_lock);
			next = g_next;
		}
		if (g_frozen.has_pos && next.serial != 0)
		{
			for (int i = 0; i < 3; i++)
				moved[i] = next.pos[i] - g_frozen.pos[i];
			walking = true;
		}
	}
	// The mouse may yet move before the card runs the warp: a frame is warped
	// while the mouse is in motion, whether or not it has moved since the frame.
	const uint64_t reported = g_last_report_us.load(std::memory_order_relaxed);
	const bool lately = have_base && reported != 0 && now - reported < 150000;
	// A frame drawn ahead of the game's own camera is warped whatever the mouse does: back by what the mouse did not do.
	const double lead[2] = {testing ? 0.0 : frame.lead[0], testing ? 0.0 : frame.lead[1]};
	const bool ahead = lead[0] != 0 || lead[1] != 0;
	if (!testing && counts[0] == 0 && counts[1] == 0 && !lately && !walking && !ahead && !looking)
	{
		g_stats.still++;
		g_able_us.store(now, std::memory_order_relaxed);
		return;
	}
	if (!testing && per_count[0] == 0 && per_count[1] == 0 && !walking && !ahead && !looking)
	{
		g_stats.untold++;
		return;
	}
	// The pitch stops short of straight up and down, as the game's does.
	const double steepest = 1.4, pitch = pitch_of(frame.axes.fwd), game_pitch = pitch - lead[1];
	double turn[2] = {per_count[0] * counts[0] - lead[0], per_count[1] * counts[1]};
	turn[1] = (std::fabs(game_pitch) < steepest ? std::clamp(game_pitch + turn[1], -steepest, steepest) : game_pitch) - pitch;
	if (testing)
	{
		turn[0] = 0.003;
		turn[1] = 0;
	}
	const Axes target = turned(frame.axes, turn[0], turn[1]);
	const double angle = between(from.fwd, target.fwd);
	if (!frozen && !(angle < 0.6))
	{
		g_stats.cut++;
		return;
	}
	if (depth == nullptr && !frozen)
	{
		g_stats.no_depth++;
		return;
	}

	ID3D12Resource *back = reinterpret_cast<ID3D12Resource *>(swapchain->get_current_back_buffer().handle);
	ID3D12CommandQueue *native_queue = reinterpret_cast<ID3D12CommandQueue *>(queue->get_native());
	if (back == nullptr || native_queue == nullptr || !own_objects())
		return;
	if (!g_warp.tried())
		g_warp.init(g_list_device.Get(), beside(L""), beside(L"framewarp-ngx-logs"));
	if (!g_warp.ready())
	{
		if (!g_gave_up.exchange(true))
			say("Frame Warp: NVIDIA's runtime is not usable here (%s); the game's frames are shown as they are", g_warp.status().c_str());
		return;
	}

	const D3D12_RESOURCE_DESC desc = back->GetDesc();
	// The picture is written by a compute pass: a format one can write that way, and copy to the buffer's.
	DXGI_FORMAT written = DXGI_FORMAT_UNKNOWN;
	switch (desc.Format)
	{
	case DXGI_FORMAT_R8G8B8A8_UNORM:
	case DXGI_FORMAT_R8G8B8A8_UNORM_SRGB:
		written = DXGI_FORMAT_R8G8B8A8_UNORM;
		break;
	case DXGI_FORMAT_R10G10B10A2_UNORM:
	case DXGI_FORMAT_R16G16B16A16_FLOAT:
		written = desc.Format;
		break;
	default:
		break;
	}
	if (written == DXGI_FORMAT_UNKNOWN)
	{
		if (!g_said_format)
			say("Frame Warp: the swap chain's format %u is not one the warp is written to here; no warp", static_cast<uint32_t>(desc.Format));
		g_said_format = true;
		return;
	}
	const uint64_t like[3] = {desc.Width, desc.Height, static_cast<uint64_t>(desc.Format)};
	if (memcmp(like, g_picture_like, sizeof(like)) != 0 || g_output == nullptr)
	{
		forget_picture();
		g_output = texture(written, desc.Width, desc.Height, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
		if (g_output == nullptr)
			return;
		memcpy(g_picture_like, like, sizeof(like));
	}
	// (The picture's size changed: the frozen frame went with it.)
	if (frozen && !g_frozen.have)
		return;
	turn_pictures();
	if (g_colour == nullptr && (g_colour = texture(written, desc.Width, desc.Height, D3D12_RESOURCE_FLAG_NONE)) == nullptr)
		return;

	const uint8_t slot = static_cast<uint8_t>(g_warps % 4);
	Own &own = g_own[slot];
	wait_for(own.sent);
	if (FAILED(own.allocator->Reset()) || FAILED(g_list->Reset(own.allocator.Get(), nullptr)))
		return;
	ID3D12GraphicsCommandList *list = g_list.Get();

	float rendered[16], aimed[16];
	world_to_view(from, rendered);
	world_to_view_at(target, moved, aimed);
	// (The projections: the one the picture was drawn with, and for the aimed camera the same seeing `zoom` degrees wider.)
	const float *const clip_drawn = frozen ? g_frozen.view_to_clip : frame.view_to_clip;
	float clip_aimed[16];
	memcpy(clip_aimed, clip_drawn, sizeof(clip_aimed));
	if (zoom > 0.5f && clip_drawn[5] != 0)
	{
		const double half = std::atan(1.0 / std::fabs(clip_drawn[5])), wider = std::min(half + zoom * 0.5 * 3.14159265358979 / 180.0, 1.5);
		const float by = static_cast<float>(std::tan(half) / std::tan(wider));
		for (const int i : {0, 5, 8, 9})
			clip_aimed[i] *= by;
	}
	WarpInputs in;
	in.colour = g_colour.Get();
	in.depth = depth.Get();
	in.output = g_output.Get();
	in.width = static_cast<uint32_t>(desc.Width);
	in.height = desc.Height;
	in.depthWidth = frame.depth_size[0];
	in.depthHeight = frame.depth_size[1];
	in.depthInverted = frame.depth_inverted;
	in.renderedWorldToView = rendered;
	in.renderedViewToClip = clip_drawn;
	in.targetWorldToView = aimed;
	in.targetViewToClip = clip_aimed;
	// The cameras as they are now, in the buffer the card reads them from when it runs the warp.
	float both[32];
	Latewarp::buildMatrixBuffer(both, aimed, clip_aimed, rendered, clip_drawn);
	EnterCriticalSection(&g_late_lock);
	memcpy(own.map, both, sizeof(both));
	own.axes = frame.axes;
	own.rendered = from;
	memcpy(own.clip_aimed, clip_aimed, sizeof(own.clip_aimed));
	own.any_distance = frozen;
	own.earlier_us = earlier_us;
	if (fg >= 2)
		(generated ? g_fg.warped : g_fg.warped_real)++;
	memcpy(own.view_to_clip, clip_drawn, sizeof(own.view_to_clip));
	own.per_count[0] = per_count[0];
	own.per_count[1] = per_count[1];
	own.base[0] = base[0];
	own.base[1] = base[1];
	own.took = floor;
	own.floor_us = floor_us;
	own.again_mouse = have_base && !testing;
	own.again = !testing && (have_base || walking);
	own.moving = counts[0] != 0 || counts[1] != 0 || testing || walking || ahead;
	own.lead[0] = lead[0];
	own.lead[1] = lead[1];
	own.turn[0] = turn[0];
	own.turn[1] = turn[1];
	own.place = walking;
	own.handed = frozen ? 0 : frame.handed;
	own.camera_us = frozen || generated || testing ? 0 : camera_us;
	memcpy(own.pos, frozen ? g_frozen.pos : frame.handed_pos, sizeof(own.pos));
	own.simulated_us = frame.simulated_us;
	own.handed_us = own.aimed_us = now;
	LeaveCriticalSection(&g_late_lock);
	rec("W,%llu,%u,%llu,%llu,%llu,%.9g,%.9g,%.7f,%.7f,%.7f,%.7f,%u,%u,%d,%d,%d\n", now, index, frame.handed, frame.game_took,
		g_arrived_count.load(std::memory_order_relaxed), per_count[0], per_count[1], lead[0], lead[1], turn[0], turn[1], g_fg_place, g_fg_size,
		generated ? 1 : 0, frozen ? 1 : 0, have_base ? 1 : 0);
	in.matrixBuffer = own.buffer.Get();

	// The frame without its HUD, if the game handed it over for this frame and it is the picture's size: NVIDIA's
	// runtime then warps what is under the HUD and leaves the HUD. The HUD's own layer too, from a game that hands
	// that over; from one that does not, its cover is worked out here.
	// (Under frame generation: the game's own picture of a frame has that frame's picture without the HUD, by the
	// frame's number. A picture frame generation made has none: see APART_SOURCE. Nor has one more than a frame's
	// pictures were counted to be, which may be either.)
	ComPtr<ID3D12Resource> scene = g_present_hudless;
	const bool beyond = fg >= 2 && g_fg_size > 1 && g_fg_place >= g_fg_size;
	if (fg >= 2)
	{
		EnterCriticalSection(&g_lock);
		scene = g_scenes[index & 3].index == index ? g_scenes[index & 3].picture : nullptr;
		LeaveCriticalSection(&g_lock);
	}
	// (While the count of pictures to a frame does not hold, no picture is taken for the game's own: taken wrongly, a
	// picture frame generation made would be warped with another frame's picture without the HUD, and the two do not
	// agree anywhere. It is handled as one that may be either.)
	const bool unsure = fg >= 2 && g_fg_steady < 2;
	if (unsure)
		g_fg.unsure++;
	bool have[2] = {scene != nullptr && !generated && !beyond && !unsure, g_present_ui != nullptr && fg < 2};
	for (int i = 0; i < 2; i++)
	{
		if (!have[i])
			continue;
		Layer &layer = i == 0 ? g_hudless : g_ui;
		ID3D12Resource *const copy = i == 0 ? scene.Get() : g_present_ui.Get();
		const D3D12_RESOURCE_DESC ours = copy->GetDesc();
		have[i] = ours.Width == desc.Width && ours.Height == desc.Height;
		if (have[i] && g_present_held[i] != nullptr && fg < 2)
		{
			// (Not copied when it was tagged: the game keeps it until the present, in the state it said.)
			const D3D12_RESOURCE_DESC theirs = g_present_held[i]->GetDesc();
			if (theirs.Width != ours.Width || theirs.Height != ours.Height || readable(theirs.Format) != static_cast<DXGI_FORMAT>(layer.like[2]))
			{
				have[i] = false;
				continue;
			}
			const D3D12_RESOURCE_STATES tagged = static_cast<D3D12_RESOURCE_STATES>(g_present_held_state[i]);
			const bool as_it_is = (tagged & D3D12_RESOURCE_STATE_COPY_SOURCE) != 0;
			D3D12_RESOURCE_BARRIER to[2] = {transition(copy, REST, D3D12_RESOURCE_STATE_COPY_DEST), transition(g_present_held[i], tagged, D3D12_RESOURCE_STATE_COPY_SOURCE)};
			D3D12_RESOURCE_BARRIER from[2] = {transition(copy, D3D12_RESOURCE_STATE_COPY_DEST, REST), transition(g_present_held[i], D3D12_RESOURCE_STATE_COPY_SOURCE, tagged)};
			list->ResourceBarrier(as_it_is ? 1 : 2, to);
			list->CopyResource(copy, g_present_held[i]);
			list->ResourceBarrier(as_it_is ? 1 : 2, from);
		}
	}
	bool hud = have[0];
	const bool worked_out = hud && !have[1];
	if (worked_out && !cover_objects(desc.Width, desc.Height))
		hud = false;
	// (A picture frame generation made: the HUD of the game's frame before it, or of one not long before, is taken off it.)
	const bool unhud = !hud && (generated || beyond || unsure) && fg_hud_objects(written, desc.Width, desc.Height) && index - g_fg_apart_of - 1 < 4;
	const bool left = hud || unhud;
	if (left && !g_said_hud)
		say("Frame Warp: the game hands over the frame without its HUD: the HUD is left out of the warp (its cover %s)",
			worked_out ? "worked out from the frame with it and the frame without" : "as the game gives it");
	if (!left && g_said_hud && !g_said_no_hud)
		say("Frame Warp: the game no longer hands over the frame without its HUD: the HUD is warped with the picture");
	g_said_no_hud = !left && g_said_hud;
	g_said_hud = left || (g_said_hud && !g_said_no_hud);

	// The buffer's picture into ours, warped, and back into the buffer.
	D3D12_RESOURCE_BARRIER barriers[2] = {transition(back, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_COPY_SOURCE),
		transition(g_colour.Get(), REST, D3D12_RESOURCE_STATE_COPY_DEST)};
	list->ResourceBarrier(2, barriers);
	list->CopyResource(g_colour.Get(), back);
	barriers[0] = transition(g_colour.Get(), D3D12_RESOURCE_STATE_COPY_DEST, REST);
	barriers[1] = transition(g_output.Get(), REST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
	list->ResourceBarrier(2, barriers);
	// What the camera holds (the gun, the arms) is left where it is: NVIDIA's mask, filled from the depth.
	const float gun = g_gun_metres.load(std::memory_order_relaxed);
	if (!frozen && gun > 0 && frame.view_to_clip[11] == 1 && frame.view_to_clip[14] != 0 &&
		work_out_mask(list, own, depth.Get(), frame.view_to_clip[10] + frame.view_to_clip[14] / gun, frame.depth_inverted))
	{
		in.noWarpMask = g_mask.Get();
		in.maskWidth = in.depthWidth;
		in.maskHeight = in.depthHeight;
		g_stats.masked++;
	}
	if (hud)
	{
		if (worked_out)
			work_out_cover(list, own, g_colour.Get(), scene.Get(), in.width, in.height);
		in.backbuffer = g_colour.Get();
		in.colour = scene.Get();
		in.uiColorAlpha = worked_out ? g_cover.Get() : g_present_ui.Get();
		g_stats.hud++;
		// (Under frame generation: what the HUD added to this frame and its cover, for the pictures made of the next.)
		if (fg >= 2 && worked_out && fg_hud_objects(written, desc.Width, desc.Height))
		{
			two_into_one(list, own, 5, g_apart_signature.Get(), g_apart_pipeline.Get(), g_colour.Get(), scene.Get(), g_fg_apart.Get(), in.width, in.height);
			two_into_one(list, own, 8, g_cover_signature.Get(), g_cover_pipeline.Get(), g_colour.Get(), scene.Get(), g_fg_cover.Get(), in.width, in.height);
			g_fg_apart_of = index;
		}
	}
	else if (unhud)
	{
		two_into_one(list, own, 11, g_unhud_signature.Get(), g_unhud_pipeline.Get(), g_colour.Get(), g_fg_apart.Get(), g_fg_scene.Get(), in.width, in.height);
		in.backbuffer = g_colour.Get();
		in.colour = g_fg_scene.Get();
		in.uiColorAlpha = g_fg_cover.Get();
		g_stats.hud++;
		g_fg.unhud++;
	}
	// A look at the warp itself. Frozen: the kept pictures are warped in place of this frame's; or, at the present
	// the frame is frozen at, this frame's pictures are kept.
	if (frozen)
	{
		in.colour = g_frozen.picture.Get();
		in.backbuffer = g_frozen.shown.Get();
		in.uiColorAlpha = g_frozen.cover.Get();
		in.depth = g_frozen.depth.Get();
		in.depthWidth = g_frozen.depth_size[0];
		in.depthHeight = g_frozen.depth_size[1];
		in.depthInverted = g_frozen.depth_inverted;
		in.noWarpMask = g_frozen.mask.Get();
		in.maskWidth = g_frozen.mask_size[0];
		in.maskHeight = g_frozen.mask_size[1];
	}
	else if (want_frozen)
	{
		g_frozen.picture = kept(list, in.colour);
		g_frozen.shown = kept(list, in.backbuffer);
		g_frozen.cover = kept(list, in.uiColorAlpha);
		g_frozen.depth = kept(list, in.depth);
		g_frozen.mask = kept(list, in.noWarpMask);
		// (What is let go of here was just copied into on this list: let go of once the card is done with it.)
		const auto let_go = [](ComPtr<ID3D12Resource> &old) {
			if (old == nullptr)
				return;
			EnterCriticalSection(&g_lock);
			g_retired.emplace_back(g_presents.load() + 600, std::move(old));
			LeaveCriticalSection(&g_lock);
			old.Reset();
		};
		if (g_frozen.shown == nullptr || g_frozen.cover == nullptr)
		{
			let_go(g_frozen.shown);
			let_go(g_frozen.cover);
		}
		g_frozen.axes = drawn;
		memcpy(g_frozen.view_to_clip, frame.view_to_clip, sizeof(g_frozen.view_to_clip));
		g_frozen.depth_size[0] = in.depthWidth;
		g_frozen.depth_size[1] = in.depthHeight;
		g_frozen.depth_inverted = in.depthInverted;
		g_frozen.mask_size[0] = g_frozen.mask != nullptr ? in.maskWidth : 0;
		g_frozen.mask_size[1] = g_frozen.mask != nullptr ? in.maskHeight : 0;
		g_frozen.has_pos = g_set_frame_camera != nullptr && frame.handed != 0 && g_place_score.load(std::memory_order_relaxed) >= PLACE_ON;
		memcpy(g_frozen.pos, frame.handed_pos, sizeof(g_frozen.pos));
		g_frozen.have = g_frozen.picture != nullptr && g_frozen.depth != nullptr;
		say("Frame Warp: the frame is frozen: %s (its HUD %s, the gun's mask %s, the camera's place %s)", g_frozen.have ? "kept" : "it could not be kept",
			g_frozen.shown != nullptr ? "kept" : "none", g_frozen.mask != nullptr ? "kept" : "none", g_frozen.has_pos ? "known" : "not known");
		if (!g_frozen.have)
		{
			// (Not tried again at every present.)
			for (ComPtr<ID3D12Resource> *old : {std::addressof(g_frozen.picture), std::addressof(g_frozen.shown), std::addressof(g_frozen.cover),
					 std::addressof(g_frozen.depth), std::addressof(g_frozen.mask)})
				let_go(*old);
			g_frozen = Frozen{};
			g_freeze.store(false);
		}
	}
	// Black where nothing was warped: the picture of places is warped in place of the frame (see CODES_SOURCE).
	ID3D12Resource *const picture = in.colour, *const shown = in.backbuffer, *const cover = in.uiColorAlpha;
	// (Places are told in 12 bits each way; the depth is read as one number a pixel.)
	const DXGI_FORMAT depth_format = in.depth != nullptr ? in.depth->GetDesc().Format : DXGI_FORMAT_UNKNOWN;
	const bool black = !testing && g_dump != 1 && g_black.load(std::memory_order_relaxed) && desc.Width <= 4096 && desc.Height <= 4096 &&
		(depth_format == DXGI_FORMAT_R32_FLOAT || depth_format == DXGI_FORMAT_R16_UNORM) && look_objects(written, desc.Width, desc.Height);
	if (black)
	{
		if (!g_codes_filled)
		{
			two_into_one(list, own, 14, g_codes_signature.Get(), g_codes_pipeline.Get(), g_look.Get(), g_look.Get(), g_codes.Get(), in.width, in.height);
			g_codes_filled = true;
		}
		in.colour = g_codes.Get();
		in.backbuffer = nullptr;
		in.uiColorAlpha = nullptr;
	}
	// (While the add-on's own layer covers the game's window, the game's own frame is not warped here: it is not seen,
	// and its pictures are warped on the layer.)
	const bool covered = g_over_showing.load() && g_extra_fps.load() > 0 && g_dump != 1 && !testing;
	bool ran = false;
	if (!covered)
	{
		std::lock_guard<std::mutex> hold(g_ngx_lock);
		ran = g_warp.evaluate(list, in);
	}
	const bool evaluated = ran || covered;
	const bool rebuilt = ran && black;
	barriers[0] = transition(g_output.Get(), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, ran && !rebuilt ? D3D12_RESOURCE_STATE_COPY_SOURCE : REST);
	barriers[1] = transition(back, D3D12_RESOURCE_STATE_COPY_SOURCE, ran ? D3D12_RESOURCE_STATE_COPY_DEST : D3D12_RESOURCE_STATE_PRESENT);
	list->ResourceBarrier(2, barriers);
	bool dumped = false;
	if (ran)
	{
		if (rebuilt)
		{
			rebuild(list, own, in, picture, shown, cover);
			list->CopyResource(back, g_look.Get());
		}
		else
			list->CopyResource(back, g_output.Get());
		// A look at this warp, if one is wanted (in the self-test: of its 300th).
		static bool looked = false;
		if (hud && !frozen && !rebuilt && angle > 0.002 && (g_dump == 1 || (testing && g_selftest <= 300 && g_dump == 0 && !looked)))
		{
			ID3D12Resource *const pictures[5] = {g_colour.Get(), in.colour, in.uiColorAlpha, g_output.Get(), depth.Get()};
			g_dump_projection[0] = frame.view_to_clip[10];
			g_dump_projection[1] = frame.view_to_clip[14];
			dumped = dump_record(list, pictures);
			looked = looked || testing;
			g_dump_angle = angle;
		}
		barriers[0] = transition(rebuilt ? g_look.Get() : g_output.Get(), D3D12_RESOURCE_STATE_COPY_SOURCE, REST);
		barriers[1] = transition(back, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PRESENT);
		list->ResourceBarrier(2, barriers);
	}	if (FAILED(list->Close()))
		return;
	ID3D12CommandList *lists[] = {g_list_inside};
	g_behind_sum += g_sent - std::min(g_sent, g_fence->GetCompletedValue());
	// The card tells when it gets to the warp, and waits there for the gate.
	const uint64_t gate = ++g_gates;
	g_gate_at_us[gate % 64] = now;
	g_sent++;
	g_sent_at_us[g_sent % 64] = now;
	g_sent_simulated_us[g_sent % 64] = 0;
	g_sent_kind[g_sent % 64] = 1;
	g_sent_slot[g_sent % 64] = slot;
	g_sent_gate[g_sent % 64] = gate;
	native_queue->Signal(g_fence.Get(), g_sent);
	native_queue->Wait(g_gate.Get(), gate);
	native_queue->ExecuteCommandLists(1, lists);
	g_sent++;
	g_sent_at_us[g_sent % 64] = now;
	g_sent_simulated_us[g_sent % 64] = frame.simulated_us;
	g_sent_kind[g_sent % 64] = evaluated ? 2 : 0;
	g_sent_slot[g_sent % 64] = slot;
	g_signalled = true;
	native_queue->Signal(g_fence.Get(), g_sent);
	g_warps++;
	own.sent = g_sent;
	if (dumped)
	{
		g_dump = 2;
		g_dump_sent = g_sent;
	}
	g_sent_known = g_sent;
	if (g_sent_event != nullptr)
		SetEvent(g_sent_event);
	if (evaluated && g_extra_fps.load(std::memory_order_relaxed) > 0)
	{
		// (For the add-on's own layer: this frame, to be warped there as often as is asked for.)
		Taken taken;
		taken.warp = true;
		taken.epoch = g_epoch.load();
		taken.at_us = now;
		taken.fence = g_fence;
		taken.ready = g_sent;
		taken.in = in;
		memcpy(taken.both, both, sizeof(both));
		memcpy(taken.rendered, rendered, sizeof(rendered));
		memcpy(taken.aimed, aimed, sizeof(aimed));
		memcpy(taken.view_to_clip, frame.view_to_clip, sizeof(taken.view_to_clip));
		EnterCriticalSection(&g_late_lock);
		copy_aim(taken.aim, own);
		LeaveCriticalSection(&g_late_lock);
		taken.colour = g_colour;
		taken.depth = depth;
		taken.hudless = hud ? scene : unhud ? g_fg_scene : nullptr;
		taken.ui = hud ? (worked_out ? g_cover : g_present_ui) : unhud ? g_fg_cover : nullptr;
		taken.mask = in.noWarpMask != nullptr ? g_mask : nullptr;
		taken.width = in.width;
		taken.height = in.height;
		taken.format = written;
		std::lock_guard<std::mutex> hold(g_taken_lock);
		g_queue_of_taken.push_back(std::move(taken));
		g_taken_now = true;
	}

	if (evaluated)
	{
		g_failures = 0;
		g_stats.warped++;
		g_able_us.store(now, std::memory_order_relaxed);
		if (ahead)
		{
			g_stats.led++;
			g_stats.lead_sum += between(frame.axes.fwd, turned(frame.axes, -lead[0], -lead[1]).fwd);
		}
		if (walking)
		{
			const double far_off = std::sqrt(moved[0] * moved[0] + moved[1] * moved[1] + moved[2] * moved[2]);
			g_stats.walked++;
			g_stats.walk_sum += far_off;
			g_stats.walk_most = std::max(g_stats.walk_most, far_off);
		}
		g_stats.angle_sum += angle;
		g_stats.angle_most = std::max(g_stats.angle_most, angle);
		g_stats.age_sum_ms += (now - frame.simulated_us) / 1e3;
		if (!g_said_first)
			say("Frame Warp: the first frame warped: %ux%u format %u, depth %ux%u%s, by %.3f degrees", in.width, in.height,
				static_cast<uint32_t>(desc.Format), in.depthWidth, in.depthHeight, in.depthInverted ? " inverted" : "", angle * 57.29577951308232);
		g_said_first = true;
		row("warp,%u,%.6f,%.6f,%.0f,%.0f,%.2f", index, turn[0], turn[1], counts[0], counts[1], (now - frame.simulated_us) / 1e3);
	}
	else
	{
		g_stats.failed++;
		if (++g_failures >= 30 && !g_gave_up.exchange(true))
			say("Frame Warp: 30 evaluations failed in a row (%s); the game's frames are shown as they are for the rest of the run", g_warp.status().c_str());
	}
}

// --- A look at how the game presents ---------------------------------------------

// With a file framewarp-presents.on next to the add-on when the game starts:
// for 240 presents, once frames are being warped, every use of the swap
// chain and of its buffers is noted (when, on which thread, from where) and
// written to framewarp-presents.csv. Nothing is changed by it. It is what
// showing frames of the add-on's own between the game's has to be built on.
struct Seen
{
	uint64_t at_us = 0, a = 0, b = 0;
	uint32_t thread = 0;
	uint8_t kind = 0, inside = 0;
	void *stack[6] = {};
};
static const uint32_t SEEN = 32768;
static Seen *g_seen = nullptr;
static std::atomic<uint32_t> g_seen_count{0};
static std::atomic<int> g_looking{0}; // 0: not, 1: looking, 2: done
static bool g_look_wanted = false;
static int g_look_presents = 0;
static uint64_t g_look_buffers[16] = {};
static uint32_t g_look_buffer_count = 0;
static thread_local bool t_presenting = false;
static std::mutex g_touched_lock;
static std::vector<void *> g_touched;
static void **g_chain_table = nullptr;
static void *g_chain_real[4] = {};
static const char *const SEEN_NAMES[] = {"present (ReShade's event)", "GetCurrentBackBufferIndex", "GetBuffer", "barrier on a back buffer", "back buffer bound as target",
	"copy to a back buffer", "list that used a back buffer executed", "Present called", "present finished", "Present1 called", "copy from a back buffer"};

static void seen(uint8_t kind, uint64_t a = 0, uint64_t b = 0)
{
	if (g_looking.load(std::memory_order_relaxed) != 1)
		return;
	const uint32_t n = g_seen_count.fetch_add(1);
	if (n >= SEEN)
		return;
	Seen &one = g_seen[n];
	one.at_us = now_us();
	one.a = a;
	one.b = b;
	one.thread = GetCurrentThreadId();
	one.kind = kind;
	one.inside = t_presenting ? 1 : 0;
	RtlCaptureStackBackTrace(2, 6, one.stack, nullptr);
}
static bool is_back(reshade::api::resource resource)
{
	for (uint32_t i = 0; i < g_look_buffer_count; i++)
		if (g_look_buffers[i] == resource.handle)
			return resource.handle != 0;
	return false;
}
static void touched(void *list)
{
	std::lock_guard<std::mutex> lock(g_touched_lock);
	if (std::find(g_touched.begin(), g_touched.end(), list) == g_touched.end())
		g_touched.push_back(list);
}
static void look_barrier(reshade::api::command_list *list, uint32_t count, const reshade::api::resource *resources, const reshade::api::resource_usage *,
	const reshade::api::resource_usage *after)
{
	if (g_looking.load(std::memory_order_relaxed) != 1)
		return;
	for (uint32_t i = 0; i < count; i++)
		if (is_back(resources[i]))
		{
			seen(3, reinterpret_cast<uint64_t>(list), static_cast<uint64_t>(after[i]));
			touched(list);
		}
}
static void look_targets(reshade::api::command_list *list, uint32_t count, const reshade::api::resource_view *targets, reshade::api::resource_view)
{
	if (g_looking.load(std::memory_order_relaxed) != 1)
		return;
	for (uint32_t i = 0; i < count; i++)
		if (targets[i].handle != 0 && is_back(list->get_device()->get_resource_from_view(targets[i])))
		{
			seen(4, reinterpret_cast<uint64_t>(list));
			touched(list);
		}
}
static bool look_copy(reshade::api::command_list *list, reshade::api::resource from, reshade::api::resource to)
{
	if (g_looking.load(std::memory_order_relaxed) == 1 && (is_back(to) || is_back(from)))
	{
		seen(is_back(to) ? 5 : 10, reinterpret_cast<uint64_t>(list));
		touched(list);
	}
	return false;
}
static bool look_copy_region(reshade::api::command_list *list, reshade::api::resource from, uint32_t, const reshade::api::subresource_box *, reshade::api::resource to,
	uint32_t, const reshade::api::subresource_box *, reshade::api::filter_mode)
{
	return look_copy(list, from, to);
}
static void look_reset(reshade::api::command_list *list)
{
	if (g_looking.load(std::memory_order_relaxed) != 1)
		return;
	std::lock_guard<std::mutex> lock(g_touched_lock);
	g_touched.erase(std::remove(g_touched.begin(), g_touched.end(), static_cast<void *>(list)), g_touched.end());
}
static void look_execute(reshade::api::command_queue *queue, reshade::api::command_list *list)
{
	if (g_looking.load(std::memory_order_relaxed) != 1)
		return;
	bool used;
	{
		std::lock_guard<std::mutex> lock(g_touched_lock);
		used = std::find(g_touched.begin(), g_touched.end(), static_cast<void *>(list)) != g_touched.end();
	}
	if (used)
		seen(6, reinterpret_cast<uint64_t>(list), reinterpret_cast<uint64_t>(queue));
}
static void look_finished(reshade::api::command_queue *, reshade::api::swapchain *)
{
	seen(8);
}
// The card's own swap chain: four of its functions pass through here while the look lasts.
static HRESULT STDMETHODCALLTYPE look_present(IDXGISwapChain *chain, UINT interval, UINT flags)
{
	seen(7, interval, flags);
	return reinterpret_cast<HRESULT(STDMETHODCALLTYPE *)(IDXGISwapChain *, UINT, UINT)>(g_chain_real[0])(chain, interval, flags);
}
static HRESULT STDMETHODCALLTYPE look_get_buffer(IDXGISwapChain *chain, UINT buffer, REFIID riid, void **out)
{
	seen(2, buffer);
	return reinterpret_cast<HRESULT(STDMETHODCALLTYPE *)(IDXGISwapChain *, UINT, REFIID, void **)>(g_chain_real[1])(chain, buffer, riid, out);
}
static HRESULT STDMETHODCALLTYPE look_present1(IDXGISwapChain1 *chain, UINT interval, UINT flags, const DXGI_PRESENT_PARAMETERS *parameters)
{
	seen(9, interval, flags);
	return reinterpret_cast<HRESULT(STDMETHODCALLTYPE *)(IDXGISwapChain1 *, UINT, UINT, const DXGI_PRESENT_PARAMETERS *)>(g_chain_real[2])(chain, interval, flags, parameters);
}
static UINT STDMETHODCALLTYPE look_index(IDXGISwapChain3 *chain)
{
	const UINT index = reinterpret_cast<UINT(STDMETHODCALLTYPE *)(IDXGISwapChain3 *)>(g_chain_real[3])(chain);
	seen(1, index);
	return index;
}
static const int CHAIN_SLOTS[4] = {8, 9, 22, 36};
static void chain_table(bool ours)
{
	static void *const mine[4] = {reinterpret_cast<void *>(&look_present), reinterpret_cast<void *>(&look_get_buffer), reinterpret_cast<void *>(&look_present1),
		reinterpret_cast<void *>(&look_index)};
	for (int i = 0; i < 4 && g_chain_table != nullptr; i++)
	{
		void **const slot = g_chain_table + CHAIN_SLOTS[i];
		if (ours)
			g_chain_real[i] = *slot;
		if (g_chain_real[i] == nullptr)
			continue;
		DWORD protection = 0;
		if (VirtualProtect(slot, sizeof(void *), PAGE_READWRITE, &protection))
		{
			*slot = ours ? mine[i] : g_chain_real[i];
			VirtualProtect(slot, sizeof(void *), protection, &protection);
		}
	}
}
static void look_start(reshade::api::swapchain *swapchain)
{
	if (g_seen == nullptr)
		g_seen = new Seen[SEEN];
	g_look_buffer_count = std::min<uint32_t>(swapchain->get_back_buffer_count(), 16);
	for (uint32_t i = 0; i < g_look_buffer_count; i++)
		g_look_buffers[i] = swapchain->get_back_buffer(i).handle;
	ComPtr<IDXGISwapChain3> chain;
	IUnknown *const native = reinterpret_cast<IUnknown *>(swapchain->get_native());
	if (native == nullptr || FAILED(native->QueryInterface(IID_PPV_ARGS(&chain))))
	{
		g_looking = 2;
		return;
	}
	DXGI_SWAP_CHAIN_DESC1 desc = {};
	chain->GetDesc1(&desc);
	say("Frame Warp: a look at the game's presents begins: the swap chain has %u buffers (%u seen through ReShade), swap effect %u, flags 0x%X, usage 0x%X",
		desc.BufferCount, g_look_buffer_count, static_cast<uint32_t>(desc.SwapEffect), desc.Flags, static_cast<uint32_t>(desc.BufferUsage));
	g_chain_table = *reinterpret_cast<void ***>(chain.Get());
	g_seen_count = 0;
	g_look_presents = 0;
	chain_table(true);
	g_looking = 1;
}
static void look_write()
{
	chain_table(false);
	const uint32_t count = std::min(g_seen_count.load(), SEEN);
	FILE *file = _wfsopen(beside(L"framewarp-presents.csv").c_str(), L"wb", _SH_DENYWR);
	if (file != nullptr)
	{
		fprintf(file, "n,us,thread,what,in_addon_present,a,b,from\n");
		for (uint32_t n = 0; n < count; n++)
		{
			const Seen &one = g_seen[n];
			fprintf(file, "%u,%llu,%u,%s,%u,%llu,%llu,", n, one.at_us - g_seen[0].at_us, one.thread, SEEN_NAMES[one.kind], one.inside, one.a, one.b);
			for (void *const address : one.stack)
			{
				HMODULE module = nullptr;
				wchar_t path[MAX_PATH] = L"";
				if (address == nullptr || !GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
						static_cast<LPCWSTR>(address), &module) || GetModuleFileNameW(module, path, MAX_PATH) == 0)
					continue;
				const wchar_t *name = wcsrchr(path, L'\\');
				fprintf(file, "%ls+%llX|", name != nullptr ? name + 1 : path, static_cast<unsigned long long>(static_cast<uint8_t *>(address) - reinterpret_cast<uint8_t *>(module)));
			}
			fprintf(file, "\n");
		}
		fclose(file);
	}
	DeleteFileW(beside(L"framewarp-presents.on").c_str());
	say("Frame Warp: the look at the game's presents is done: %u things noted over %d presents (framewarp-presents.csv)", count, g_look_presents);
}

static void on_present_inner(reshade::api::command_queue *queue, reshade::api::swapchain *swapchain);
static void on_present(reshade::api::command_queue *queue, reshade::api::swapchain *swapchain, const reshade::api::rect *, const reshade::api::rect *,
	uint32_t, const reshade::api::rect *)
{
	if (g_look_wanted && g_looking.load() == 0 && g_said_first && g_stats.warped > 20)
		look_start(swapchain);
	if (g_looking.load() == 1)
	{
		seen(0, swapchain->get_current_back_buffer_index(), reinterpret_cast<uint64_t>(queue));
		if (++g_look_presents > 240 || g_seen_count.load() >= SEEN)
		{
			g_looking = 2;
			look_write();
		}
	}
	t_presenting = true;
	on_present_inner(queue, swapchain);
	t_presenting = false;
}

static void on_present_inner(reshade::api::command_queue *queue, reshade::api::swapchain *swapchain)
{
	// (Not the add-on's own layer.)
	if (g_over_window.load() != nullptr && static_cast<HWND>(swapchain->get_hwnd()) == g_over_window.load())
		return;
	rec_flush();
	// When the game began to simulate the frame being presented (once a frame).
	static uint32_t last = 0xFFFFFFFFu;
	const uint32_t index = g_presenting.load(std::memory_order_relaxed);
	g_signalled = false;
	g_present_simulated_us = 0;
	{
		static uint64_t first_us = 0;
		const uint64_t at = now_us();
		g_present_again = index == last;
		if (!g_present_again)
		{
			const uint32_t size = first_us != 0 ? g_fg_place + 1 : 1;
			g_fg_steady = size == g_fg_size ? std::min<uint32_t>(g_fg_steady + 1, 1000) : 0;
			g_fg_size = size;
			g_fg_sizes[std::min<uint32_t>(g_fg_size, 7)]++;
			g_fg_place = 0;
			if (first_us != 0 && at - first_us > 2000 && at - first_us < 100000)
				g_fg_frame_us = g_fg_frame_us == 0 ? at - first_us : (g_fg_frame_us * 7 + (at - first_us)) / 8;
			first_us = at;
			g_fg.first++;
			g_game_frames++;
			g_fg.first_thread = GetCurrentThreadId();
		}
		else
		{
			g_fg_place++;
			g_fg.again++;
			g_fg.again_thread = GetCurrentThreadId();
			const uint64_t gap = at - first_us;
			g_fg.gap_sum_us += gap;
			if (gap > g_fg.gap_most_us.load())
				g_fg.gap_most_us = gap;
		}
	}
	if (index != last)
	{
		EnterCriticalSection(&g_lock);
		const Frame &frame = g_frames[index & 63];
		if (frame.index == index && frame.has_mouse)
			g_present_simulated_us = frame.simulated_us;
		LeaveCriticalSection(&g_lock);
	}
	last = index;

	// The frame's layers, if the game tagged them since the last present.
	EnterCriticalSection(&g_lock);
	for (int i = 0; i < 2; i++)
	{
		Layer &layer = i == 0 ? g_hudless : g_ui;
		// (Held, not copied: its copy is made at the present, in a texture like the game's.)
		if (layer.fresh && layer.held != nullptr && g_device != nullptr)
		{
			const D3D12_RESOURCE_DESC desc = layer.held->GetDesc();
			const uint64_t like[3] = {desc.Width, desc.Height, static_cast<uint64_t>(readable(desc.Format))};
			if (layer.copy != nullptr && memcmp(like, layer.like, sizeof(like)) != 0)
				g_retired.emplace_back(g_presents.load() + 600, std::move(layer.copy));
			if (layer.copy == nullptr && desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D && desc.SampleDesc.Count == 1)
			{
				layer.copy = texture(readable(desc.Format), desc.Width, desc.Height, D3D12_RESOURCE_FLAG_NONE);
				memcpy(layer.like, like, sizeof(like));
			}
		}
		const bool have = layer.fresh && layer.copy != nullptr;
		(i == 0 ? g_present_hudless : g_present_ui) = have ? layer.copy : nullptr;
		g_present_held[i] = have && !layer.copied ? layer.held : nullptr;
		g_present_held_state[i] = layer.held_state;
		layer.fresh = layer.copied = false;
		layer.held = nullptr;
	}
	LeaveCriticalSection(&g_lock);
	if (g_dump == 2 && g_fence != nullptr && g_fence->GetCompletedValue() >= g_dump_sent)
	{
		g_dump = 0;
		dump_write();
	}
	else if (g_dump == 0 && (g_presents.load(std::memory_order_relaxed) & 63) == 0 &&
		GetFileAttributesW(beside(L"framewarp-dump.on").c_str()) != INVALID_FILE_ATTRIBUTES)
		g_dump = 1;
	// How near the gun is, for this game (looked up a few times a second).
	if ((g_presents.load(std::memory_order_relaxed) & 63) == 0)
	{
		float metres = 0;
		if (FILE *file = _wfsopen(beside(L"framewarp-gun.txt").c_str(), L"rb", _SH_DENYNO))
		{
			if (fscanf(file, "%f", &metres) != 1)
				metres = 0;
			fclose(file);
		}
		if (!(metres > 0 && metres < 100))
			metres = 0;
		if (g_gun_metres.exchange(metres) != metres)
			say("Frame Warp: what is nearer than %.3f metres is left out of the warp (framewarp-gun.txt; 0: nothing)", metres);
		// How far ahead the game's frames are drawn: a share of the time a frame takes to the screen (no file: the default; a file that says 0: not at all).
		float share = AHEAD_DEFAULT;
		if (FILE *file = _wfsopen(beside(L"framewarp-ahead.txt").c_str(), L"rb", _SH_DENYNO))
		{
			if (fscanf(file, "%f", &share) != 1)
				share = 0;
			fclose(file);
		}
		if (!(share > 0 && share <= AHEAD_MOST) || g_set_frame_camera == nullptr)
			share = 0;
		if (g_ahead_share.exchange(share) != share)
			say("Frame Warp: frames are drawn %.2f of their time to the screen ahead (framewarp-ahead.txt; 0: not at all)", share);
	}
	if ((g_presents.load(std::memory_order_relaxed) & 15) == 0)
	{
		int test = 0;
		if (FILE *file = _wfsopen(beside(L"framewarp-layer-test.txt").c_str(), L"rb", _SH_DENYNO))
		{
			if (fscanf(file, "%d", &test) != 1 || test < 0 || test > 7)
				test = 0;
			fclose(file);
		}
		if (g_layer_test.exchange(test) != test)
			say("Frame Warp extra: test %d (framewarp-layer-test.txt; 1: frames between the game's warped but not shown, 2: shown but not warped, 3: none, "
				"5: the layer a small square, 6: the layer hidden, 7: the game's frames not held back, 0: no test)", test);
	}
	{
		static uint64_t since = 0, presents_then = 0, shown_then = 0, first_then = 0;
		const uint64_t now = now_us(), presents = g_presents.load(std::memory_order_relaxed), shown = g_over.presents.load(), first = g_game_frames.load();
		if (since == 0 || now - since >= 1000000)
		{
			if (since != 0)
			{
				const float base = (presents - presents_then) * 1e6f / (now - since);
				g_fps_base.store(base);
				g_fps_game.store((first - first_then) * 1e6f / (now - since));
				g_fps_shown.store(g_over_showing.load() ? (shown - shown_then) * 1e6f / (now - since) : base);
			}
			since = now;
			presents_then = presents;
			shown_then = shown;
			first_then = first;
		}
	}
	// While the layer is shown, the game's frame is not handed on before the card has the one before done (see g_layer_test).
	if (g_layer_test.load() != 7 && g_over_showing.load() && g_fence != nullptr && g_fence->GetCompletedValue() < g_sent)
	{
		static const HANDLE waited = CreateEventW(nullptr, FALSE, FALSE, nullptr);
		const uint64_t from = now_us();
		if (waited != nullptr && SUCCEEDED(g_fence->SetEventOnCompletion(g_sent, waited)))
			WaitForSingleObject(waited, 50);
		g_over.held++;
		g_over.held_sum_us += now_us() - from;
	}
	open_stale_gates(now_us());
	g_taken_now = false;
	warp_at_present(queue, swapchain);
	// (A frame that was not warped is shown on the add-on's own layer as it is.)
	if (!g_taken_now && g_extra_fps.load(std::memory_order_relaxed) > 0 && g_on.load() && !g_gave_up.load())
		take_plain(queue, swapchain);
	g_present_hudless.Reset();
	g_present_ui.Reset();

	// Not warped: the card is still asked when it has the frame done.
	if (g_signalled || queue == nullptr || swapchain->get_device()->get_api() != reshade::api::device_api::d3d12 || !own_objects())
		return;
	ID3D12CommandQueue *native_queue = reinterpret_cast<ID3D12CommandQueue *>(queue->get_native());
	if (native_queue == nullptr)
		return;
	g_sent++;
	g_sent_at_us[g_sent % 64] = now_us();
	g_sent_simulated_us[g_sent % 64] = g_present_simulated_us;
	g_sent_kind[g_sent % 64] = 0;
	native_queue->Signal(g_fence.Get(), g_sent);
	g_sent_known = g_sent;
	if (g_sent_event != nullptr)
		SetEvent(g_sent_event);
}

// The big counter on the game's own frames: the picture of its pieces as a texture of ReShade's (made once for a
// device), and a black window of ReShade's in the top left corner with the pieces put in it.
static reshade::api::device *g_big_device = nullptr;
static reshade::api::resource g_big_texture = {};
static reshade::api::resource_view g_big_view = {};

static void on_destroy_device(reshade::api::device *device)
{
	// (Its textures go with it.)
	if (device == g_big_device)
	{
		g_big_device = nullptr;
		g_big_texture = {};
		g_big_view = {};
	}
}

static void draw_big(reshade::api::effect_runtime *runtime)
{
	if (runtime == nullptr || !big_ready())
		return;
	reshade::api::device *const device = runtime->get_device();
	if (device != g_big_device)
	{
		g_big_device = device;
		g_big_texture = {};
		g_big_view = {};
		reshade::api::subresource_data data = {};
		data.data = g_big.pixels.data();
		data.row_pitch = ATLAS_WIDTH * 4;
		data.slice_pitch = ATLAS_WIDTH * ATLAS_HEIGHT * 4;
		if (!device->create_resource(reshade::api::resource_desc(ATLAS_WIDTH, ATLAS_HEIGHT, 1, 1, reshade::api::format::r8g8b8a8_unorm, 1, reshade::api::memory_heap::default_,
					reshade::api::resource_usage::shader_resource),
				&data, reshade::api::resource_usage::shader_resource, &g_big_texture) ||
			!device->create_resource_view(g_big_texture, reshade::api::resource_usage::shader_resource,
				reshade::api::resource_view_desc(reshade::api::format::r8g8b8a8_unorm, 0, 1, 0, 1), &g_big_view))
		{
			g_big_view = {};
			say("Frame Warp: the big counter's picture could not be handed to ReShade; it is not shown");
		}
	}
	if (g_big_view.handle == 0)
		return;
	BigRow rows[3];
	const int count = big_rows(rows);
	ImGui::SetNextWindowPos(ImVec2(24, 24), ImGuiCond_Always, ImVec2(0, 0));
	ImGui::SetNextWindowSize(ImVec2(static_cast<float>(g_big.width), static_cast<float>(big_height(count))), ImGuiCond_Always);
	ImGui::SetNextWindowBgAlpha(1.0f);
	ImGui::PushStyleColor(ImGuiCol_WindowBg, ImVec4(0, 0, 0, 1));
	ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(0, 0));
	ImGui::PushStyleVar(ImGuiStyleVar_WindowMinSize, ImVec2(1, 1));
	ImGui::PushStyleVar(ImGuiStyleVar_WindowBorderSize, 0.0f);
	ImGui::PushStyleVar(ImGuiStyleVar_WindowRounding, 0.0f);
	if (ImGui::Begin("##framewarp-big", nullptr, ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoInputs | ImGuiWindowFlags_NoSavedSettings |
			ImGuiWindowFlags_NoFocusOnAppearing | ImGuiWindowFlags_NoNav | ImGuiWindowFlags_NoMove))
		big_compose(rows, count, [](const Piece &piece, int x, int y) {
			ImGui::SetCursorPos(ImVec2(static_cast<float>(x), static_cast<float>(y)));
			ImGui::Image(ImTextureRef(static_cast<ImTextureID>(g_big_view.handle)), ImVec2(static_cast<float>(piece.w), static_cast<float>(piece.h)),
				ImVec2(static_cast<float>(piece.x) / ATLAS_WIDTH, static_cast<float>(piece.y) / ATLAS_HEIGHT),
				ImVec2(static_cast<float>(piece.x + piece.w) / ATLAS_WIDTH, static_cast<float>(piece.y + piece.h) / ATLAS_HEIGHT));
		});
	ImGui::End();
	ImGui::PopStyleVar(4);
	ImGui::PopStyleColor(1);
}

// The counter on screen (drawn by ReShade after the warp, so it is not warped).
static void draw_counter(reshade::api::effect_runtime *runtime)
{
	const bool on = g_on.load() && !g_gave_up.load();
	// (ReShade draws this on the game's frames, which are under the add-on's own layer while that is shown: the two numbers are written on the layer then.)
	if (on && g_extra_fps.load() > 0 && g_over_showing.load())
		return;
	if (g_osd_big.load())
		draw_big(runtime);
	if (g_osd_hide.load())
		return;
	ImGui::Text("Base fps: %.0f", g_fps_base.load());
	ImGui::Text("Shown fps: %.0f", g_fps_shown.load());
	const float game = g_osd_game_ms.load(), warp = g_osd_warp_ms.load();
	const uint64_t warped_at = g_osd_warp_at_us.load();
	const bool warping = on && warped_at != 0 && now_us() - warped_at < 1500000;
	ImGui::Text("Frame Warp %s", g_gave_up.load() ? "FAILED" : !on ? "OFF" : g_osd_trusted.load() ? "ON" : "ON (learning the mouse)");
	if (g_set_frame_camera != nullptr)
		ImGui::Text("Draw ahead: %.2f", g_ahead_share.load());
	if (game <= 0)
	{
		ImGui::TextUnformatted("Mouse delay: waiting for the game");
		return;
	}
	if (warping)
	{
		ImGui::Text("Mouse delay: %.0f ms", warp);
		ImGui::Text("Without warp: %.0f ms", game);
	}
	else
	{
		ImGui::Text("Mouse delay: %.0f ms", game);
		ImGui::TextUnformatted(on ? "(not warping: mouse still)" : "(warp off)");
	}
}

// The add-on's own settings, in ReShade's menu (Add-ons, under Frame Warp).
static void draw_settings(reshade::api::effect_runtime *)
{
	// (What a setting does, when the mouse is on it.)
	const auto tip = [](const char *text) {
		if (ImGui::IsItemHovered(0))
			ImGui::SetTooltip("%s", text);
	};
	bool on = g_on.load();
	if (ImGui::Checkbox("Frame Warp (F10)", &on))
	{
		g_on.store(on);
		say("Frame Warp switched %s (menu)", on ? "on" : "off");
	}
	if (g_set_frame_camera != nullptr)
	{
		bool move = g_move.load();
		if (ImGui::Checkbox("Movement", &move))
		{
			g_move.store(move);
			reshade::set_config_value(nullptr, "FrameWarp", "Movement", move);
			say("Frame Warp: the camera's movement is %s the warp (menu)", move ? "in" : "left out of");
		}
		tip("Walking is in the warp too: the picture is moved to the game's newest camera position.");
	}
	bool generate = g_fg_test.load() != 0;
	if (ImGui::Checkbox("Frame generation", &generate))
	{
		const int fg = generate ? 3 : 0;
		g_fg_test.store(fg);
		reshade::set_config_value(nullptr, "FrameWarp", "FrameGen", fg);
		say("Frame Warp: the experiment with frame generation is set to %d (menu)", fg);
	}
	tip("DLSS Frame Generation, with every picture it shows warped. Extra frames are off while it is on.");
	if (generate)
	{
		const int most = g_fg_most.load() != 0 ? std::clamp(static_cast<int>(g_fg_most.load()) + 1, 2, FG_MULT_MOST) : FG_MULT_MOST;
		int mult = std::clamp(g_fg_mult.load(), 2, most);
		if (ImGui::SliderInt("Multiplier", &mult, 2, most, "%dx"))
		{
			mult = std::clamp(mult, 2, most);
			g_fg_mult.store(mult);
			reshade::set_config_value(nullptr, "FrameWarp", "FrameGenMult", mult);
			say("Frame Warp: frame generation is asked for %d pictures to a frame (menu; 0: what the game asks)", mult);
		}
		tip("How many pictures are shown for each frame the game draws.");
	}
	int extra = g_extra_fps.load();
	// (The same slider under either name: what comes after ## is not shown.)
	if (ImGui::SliderInt(generate ? "Extra frames (off with frame generation)##extra" : "Extra frames (fps)##extra", &extra, 0, EXTRA_MOST + 1,
			extra > EXTRA_MOST ? "no limit" : "%d"))
	{
		extra = std::clamp(extra, 0, EXTRA_MOST + 1);
		g_extra_fps.store(extra);
		reshade::set_config_value(nullptr, "FrameWarp", "ExtraFps", extra);
	}
	tip("The game's newest frame shown again, aimed at the mouse. 0 = off, far right = no limit. Paused while this menu is open.");
	if (const char *const breaker = !generate ? layer_breaker() : nullptr)
		ImGui::Text("Extra frames are off: close %s and restart the game.", breaker);
	int delay = g_input_delay_ms.load();
	if (ImGui::SliderInt("Input delay (ms)", &delay, 0, INPUT_DELAY_MOST))
	{
		delay = std::clamp(delay, 0, INPUT_DELAY_MOST);
		g_input_delay_ms.store(delay);
		reshade::set_config_value(nullptr, "FrameWarp", "InputDelay", delay);
		say("Frame Warp: input delay %d ms (menu)", delay);
	}
	tip("Aims where the mouse pointed this long ago: smaller warps, a later turn.");
	float share = g_ahead_share.load();
	if (g_set_frame_camera != nullptr)
	{
		if (ImGui::SliderFloat("Draw ahead", &share, 0.0f, 2.0f, "%.2f"))
			set_ahead(share, false);
		if (ImGui::IsItemDeactivatedAfterEdit())
			set_ahead(g_ahead_share.load());
		tip("How far ahead the game draws each frame, guessed from the mouse. 1 = the whole way to the screen, 0 = off. Page Up / Page Down in the game.");
	}
	// A look at the warp itself: not for play, and not kept from one run of the game to the next.
	if (!ImGui::CollapsingHeader("Advanced", 0))
		return;
	bool freeze = g_freeze.load();
	if (ImGui::Checkbox("Freeze the frame", &freeze))
	{
		g_freeze.store(freeze);
		say("Frame Warp: freezing the frame switched %s (menu)", freeze ? "on" : "off");
	}
	tip("No new frames are shown: the last one is warped to wherever you look or walk. Close this menu to look around.");
	float zoom = g_zoom_out.load();
	if (ImGui::SliderFloat("Zoom out", &zoom, 0.0f, 70.0f, zoom < 0.5f ? "off" : "+%.0f deg"))
	{
		g_zoom_out.store(std::clamp(zoom, 0.0f, 70.0f));
		say("Frame Warp: the view is zoomed out by %.0f degrees (menu)", zoom);
	}
	tip("Only the warp's aimed camera sees wider, so the frame sits inside the screen and its edges show.");
	bool black = g_black.load();
	if (ImGui::Checkbox("Black where nothing is warped", &black))
	{
		g_black.store(black);
		g_black_auto.store(false);
		say("Frame Warp: black where nothing is warped switched %s (menu)", black ? "on" : "off");
	}
	tip("NVIDIA's warp leaves the old pixel where it has nothing to show. This draws those pixels black instead. Comes on with the two above.");
	if (g_set_frame_camera != nullptr)
	{
		static float last = AHEAD_DEFAULT;
		bool ahead = share > 0;
		if (ahead)
			last = share;
		if (ImGui::Checkbox("Draw ahead on", &ahead))
			set_ahead(ahead ? last : 0.0f);
		tip("Switches draw ahead off and back on at the value it had.");
	}
	ImGui::TextUnformatted("No extra frames while any of the first three is on.");
	bool hide = g_osd_hide.load();
	if (ImGui::Checkbox("Hide the small counters", &hide))
	{
		g_osd_hide.store(hide);
		reshade::set_config_value(nullptr, "FrameWarp", "HideCounters", hide ? 1 : 0);
	}
	tip("Hides the fps and mouse delay lines ReShade draws, and the fps box of the extra frames.");
	bool big = g_osd_big.load();
	if (ImGui::Checkbox("Big fps and latency", &big))
	{
		g_osd_big.store(big);
		reshade::set_config_value(nullptr, "FrameWarp", "BigCounter", big ? 1 : 0);
	}
	tip("A big black box in the top left corner: fps and latency. Base and generated fps apart while frame generation runs.");
	bool record = g_rec.load();
	if (ImGui::Checkbox("Record mouse and frames (3 min)", &record))
		g_rec.store(record);
	tip("Writes framewarp-record.csv next to the game, to tune draw ahead from. Changes nothing in the game. Unticks itself when done.");
	if (const uint64_t began = g_rec_began_us.load())
	{
		ImGui::SameLine();
		ImGui::Text("%d s left", static_cast<int>((REC_MOST_US - std::min(now_us() - began, REC_MOST_US)) / 1000000));
	}
}

static void on_init_swapchain(reshade::api::swapchain *swapchain, bool resize)
{
	if (g_over_window.load() != nullptr && static_cast<HWND>(swapchain->get_hwnd()) == g_over_window.load())
		return;
	reshade::api::device *device = swapchain->get_device();
	const reshade::api::resource_desc desc = device->get_resource_desc(swapchain->get_current_back_buffer());
	g_game_window.store(static_cast<HWND>(swapchain->get_hwnd()));
	say("Frame Warp: swap chain %s: %ux%u, format %u", resize ? "resized" : "made", desc.texture.width, desc.texture.height,
		static_cast<uint32_t>(desc.texture.format));
}

static bool on_open_overlay(reshade::api::effect_runtime *, bool open, reshade::api::input_source)
{
	// (ReShade draws its menu on the game's frames alone: none of the add-on's own while it is open.)
	g_menu_open.store(open);
	return false;
}

static void on_destroy_swapchain(reshade::api::swapchain *swapchain, bool)
{
	if (g_over_window.load() != nullptr && static_cast<HWND>(swapchain->get_hwnd()) == g_over_window.load())
		return;
	if (g_fence != nullptr)
		forget_picture();
}

// --- The add-on ---------------------------------------------------------------

extern "C" __declspec(dllexport) const char *NAME = "Frame Warp";
extern "C" __declspec(dllexport) const char *DESCRIPTION =
	"NVIDIA Reflex 2 Frame Warp for games that use Streamline. F10 switches it on and off.";

// ReShade calls these each time it loads and unloads its add-ons; the
// module itself stays (the game holds functions of ours).
extern "C" __declspec(dllexport) bool AddonInit(HMODULE addon_module, HMODULE reshade_module)
{
	if (!reshade::register_addon(addon_module, reshade_module))
		return false;
	reshade::register_event<reshade::addon_event::init_swapchain>(on_init_swapchain);
	reshade::register_event<reshade::addon_event::destroy_swapchain>(on_destroy_swapchain);
	reshade::register_event<reshade::addon_event::destroy_device>(on_destroy_device);
	reshade::register_event<reshade::addon_event::present>(on_present);
	reshade::register_event<reshade::addon_event::init_command_list>(on_init_command_list);
	reshade::register_overlay("OSD", draw_counter);
	reshade::register_overlay(nullptr, draw_settings);
	bool move = true;
	if (reshade::get_config_value(nullptr, "FrameWarp", "Movement", move))
		g_move.store(move);
	int extra = 0;
	int counters = 0;
	if (reshade::get_config_value(nullptr, "FrameWarp", "HideCounters", counters))
		g_osd_hide.store(counters != 0);
	if (reshade::get_config_value(nullptr, "FrameWarp", "BigCounter", counters))
		g_osd_big.store(counters != 0);
	if (reshade::get_config_value(nullptr, "FrameWarp", "ExtraFps", extra))
		g_extra_fps.store(std::clamp(extra, 0, EXTRA_MOST + 1));
	int delay = 0;
	if (reshade::get_config_value(nullptr, "FrameWarp", "InputDelay", delay))
		g_input_delay_ms.store(std::clamp(delay, 0, INPUT_DELAY_MOST));
	int fg = 0;
	if (reshade::get_config_value(nullptr, "FrameWarp", "FrameGen", fg))
		g_fg_test.store(std::clamp(fg, 0, 3));
	int mult = 0;
	if (reshade::get_config_value(nullptr, "FrameWarp", "FrameGenMult", mult))
		g_fg_mult.store(mult >= 2 && mult <= FG_MULT_MOST ? mult : 0);
	reshade::register_event<reshade::addon_event::reshade_open_overlay>(on_open_overlay);
	static bool started = false;
	if (!started)
	{
		started = true;
		if (const HANDLE thread = CreateThread(nullptr, 0, over_thread, nullptr, 0, nullptr))
			CloseHandle(thread);
	}
	if (GetFileAttributesW(beside(L"framewarp-presents.on").c_str()) != INVALID_FILE_ATTRIBUTES)
	{
		g_look_wanted = true;
		reshade::register_event<reshade::addon_event::barrier>(look_barrier);
		reshade::register_event<reshade::addon_event::bind_render_targets_and_depth_stencil>(look_targets);
		reshade::register_event<reshade::addon_event::copy_resource>(look_copy);
		reshade::register_event<reshade::addon_event::copy_texture_region>(look_copy_region);
		reshade::register_event<reshade::addon_event::reset_command_list>(look_reset);
		reshade::register_event<reshade::addon_event::execute_command_list>(look_execute);
		reshade::register_event<reshade::addon_event::finish_present>(look_finished);
	}
	redirect_all();
	hook_frame_camera();
	start_mouse();
	return true;
}

extern "C" __declspec(dllexport) void AddonUninit(HMODULE addon_module, HMODULE reshade_module)
{
	reshade::unregister_addon(addon_module, reshade_module);
}

BOOL APIENTRY DllMain(HMODULE module, DWORD reason, LPVOID)
{
	if (reason == DLL_PROCESS_ATTACH)
	{
		g_module = module;
		DisableThreadLibraryCalls(module);
		InitializeCriticalSection(&g_lock);
		InitializeCriticalSection(&g_trace_lock);
		InitializeCriticalSection(&g_late_lock);
		QueryPerformanceFrequency(&g_frequency);
		QueryPerformanceCounter(&g_started);
		// Never unloaded: the game's import table and what it asked Streamline for point here.
		HMODULE pinned = nullptr;
		GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, reinterpret_cast<LPCWSTR>(&DllMain), &pinned);
		if (GetFileAttributesW(beside(L"framewarp-selftest.on").c_str()) != INVALID_FILE_ATTRIBUTES)
			g_selftest = 600;
		if (GetFileAttributesW(beside(L"framewarp-trace.on").c_str()) != INVALID_FILE_ATTRIBUTES)
		{
			g_trace = _wfsopen(beside(L"framewarp-trace.csv").c_str(), L"wb", _SH_DENYWR);
			if (g_trace != nullptr)
				setvbuf(g_trace, nullptr, _IOFBF, 1 << 20);
		}
	}
	return TRUE;
}

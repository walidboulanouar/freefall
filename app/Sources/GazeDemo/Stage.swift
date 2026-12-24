import FreefallGaze
import SwiftUI

struct Stage: View {
    @ObservedObject var demo: Experiment
    private let sea = Color(red: 0.0, green: 0.39, blue: 0.40)
    private let ink = Color(red: 0.08, green: 0.16, blue: 0.22)

    private func card(_ icon: String, _ city: String, _ temp: String, _ detail: String, _ tint: Color) -> some View {
        VStack(spacing: 19) {
            HStack {
                Text(city).font(.title2.bold())
                Spacer()
                Image(systemName: icon).font(.title).symbolRenderingMode(.multicolor)
            }
            Text(temp).font(.system(size: 40, weight: .medium, design: .rounded))
            Text(detail).font(.body).foregroundStyle(.secondary).frame(height: 25)
        }
        .padding(28)
        .background(tint, in: RoundedRectangle(cornerRadius: 24))
    }

    private func ring(_ p: CGPoint, label: String) -> some View {
        Circle().stroke(.white, lineWidth: 7).overlay(Circle().stroke(sea, lineWidth: 3))
            .frame(width: 100, height: 100)
            .overlay(alignment: .top) {
                Text(label).font(.caption.monospaced().bold()).foregroundStyle(.white)
                    .padding(.horizontal, 9).padding(.vertical, 5).background(sea, in: Capsule()).offset(y: -16)
            }.position(p).allowsHitTesting(false)
    }

    var body: some View {
        GeometryReader { proxy in
            let s = proxy.size
            let refs = demo.example.run()
            ZStack {
                Color(red: 0.96, green: 0.97, blue: 0.98)
                if let dot = demo.target {
                    Text(demo.status).font(.title3.bold()).offset(y: 84)
                    Circle().fill(sea).frame(width: 18, height: 18)
                        .overlay(Circle().stroke(sea.opacity(0.35), lineWidth: 2).padding(-9))
                        .position(x: dot.x * s.width, y: dot.y * s.height)
                    Button("Stop camera") { demo.stop() }.position(x: s.width / 2, y: 24)
                } else {
                    HStack(spacing: 48) {
                        card("sun.max.fill", "Lisbon", "24°", "Clear skies   ·   12 km/h", Color.orange.opacity(0.16))
                        card("cloud.rain.fill", "Oslo", "11°", "Light rain   ·   8 km/h", Color.blue.opacity(0.12))
                    }.padding(.horizontal, 24)
                    VStack(alignment: .leading, spacing: 12) {
                        HStack {
                            Label("FREEFALL   /   GAZE", systemImage: "eye").font(.headline).foregroundStyle(sea)
                            Spacer()
                            Text(demo.cameraOn ? "LOCAL CAMERA" : "OFFLINE REPLAY").font(.caption.monospaced().bold())
                        }
                        Text(demo.cameraOn ? "Where are you looking?" : demo.example.question).font(.largeTitle.bold())
                        if demo.cameraOn {
                            Text(demo.status).monospacedDigit()
                        } else {
                            Picker("Scenario", selection: $demo.example) {
                                ForEach(Replay.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                            }.pickerStyle(.segmented).labelsHidden()
                        }
                        Spacer()
                        if demo.cameraOn {
                            HStack {
                                Button(demo.word == nil ? "Mark this   ·   Space" : "Resume   ·   Space") {
                                    demo.mark()
                                }
                                .keyboardShortcut(.space, modifiers: []).buttonStyle(.borderedProminent).tint(sea)
                                Spacer()
                                Button("Stop camera") { demo.stop() }
                            }
                        } else {
                            Text("Look left  1.00 s     →     Look right  1.60 s     →     End  2.10 s")
                                .font(.body.monospaced()).foregroundStyle(.secondary)
                            Text(
                                String(format: "Word  %.2f s    ·    ", demo.example.word)
                                    + (refs.isEmpty
                                        ? "Signal lost. Ask for clarification."
                                        : refs.map { String(format: "Frame #%d  %.2f s", $0.seq, $0.captured) }.joined(
                                            separator: "    →    "))
                            )
                            .font(.headline.monospaced()).foregroundStyle(sea)
                            Divider()
                            HStack {
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(
                                        demo.modelURL == nil
                                            ? "Try nine-point calibration" : "Local model   ·   research use only"
                                    ).bold()
                                    Text(
                                        demo.status.isEmpty
                                            ? "No mic, screen capture or uploads. Esc stops the camera." : demo.status
                                    )
                                    .font(.callout).foregroundStyle(.secondary)
                                }
                                Spacer()
                                Button("Start camera") { demo.start(size: s) }.buttonStyle(.borderedProminent).tint(sea)
                            }
                        }
                    }.padding(32)
                    if demo.cameraOn {
                        if let p = demo.frozen?.pixel ?? demo.point {
                            ring(p, label: demo.frozen == nil ? "Estimate" : "At Space")
                        }
                    } else {
                        ForEach(refs.indices, id: \.self) { i in
                            let hint = refs[i]
                            ring(
                                CGPoint(x: hint.pixel.x * s.width / 960, y: hint.pixel.y * s.height / 480),
                                label: "#\(hint.seq)")
                        }
                    }
                }
            }.foregroundStyle(ink).preferredColorScheme(.light)
                .onChange(of: s) { _, _ in
                    if demo.cameraOn { demo.stop("Window size changed. Recalibrate to continue.") }
                }
        }
    }
}

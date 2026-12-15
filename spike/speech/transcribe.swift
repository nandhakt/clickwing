// Phase 0 throwaway. Does SpeechAnalyzer transcribe on this Mac, on the device?
// Input is an audio file (made with `say`), so no microphone permission is involved.
// usage: swiftc -parse-as-library transcribe.swift -o transcribe && ./transcribe clip.aiff
import AVFoundation
import Speech

@main
struct Main {
    static func main() async {
        do {
            let url = URL(fileURLWithPath: CommandLine.arguments[1])
            let transcriber = SpeechTranscriber(locale: Locale(identifier: "en-US"), preset: .transcription)
            let started = Date()
            if let request = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
                print("speech model not installed: fetching it from Apple")
                try await request.downloadAndInstall()
            } else {
                print("speech model already installed")
            }
            let analyzer = SpeechAnalyzer(modules: [transcriber])
            let file = try AVAudioFile(forReading: url)
            async let text = transcriber.results.reduce(into: "") { $0 += String($1.text.characters) }
            let begun = Date()
            if let last = try await analyzer.analyzeSequence(from: file) {
                try await analyzer.finalizeAndFinish(through: last)
            } else {
                await analyzer.cancelAndFinishNow()
            }
            let result = try await text
            print("transcript: \(result)")
            print(String(format: "setup %.0f ms, transcription %.0f ms", begun.timeIntervalSince(started) * 1000, Date().timeIntervalSince(begun) * 1000))
        } catch {
            print("FAILED: \(error)")
            exit(1)
        }
    }
}

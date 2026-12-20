use std::sync::mpsc::Receiver;
use std::time::SystemTime;

use jarvis_core::{audio, conversation, audio_buffer::AudioRingBuffer, audio_processing, commands, config, listener, recorder, stt, intent, voices, ipc::{self, IpcEvent}, i18n, slots};
use rand::seq::SliceRandom;

use crate::should_stop;

// VAD state machine
#[derive(Debug, Clone, Copy, PartialEq)]
enum VadState {
    WaitingForVoice,
    VoiceActive,
}

pub fn start(text_cmd_rx: Receiver<String>, rt: &tokio::runtime::Runtime) -> Result<(), ()> {
    main_loop(text_cmd_rx, rt)
}

fn main_loop(text_cmd_rx: Receiver<String>, rt: &tokio::runtime::Runtime) -> Result<(), ()> {
    let frame_length: usize = 512;
    let sample_rate: usize = 16000;
    let mut frame_buffer: Vec<i16> = vec![0; frame_length];
    
    // ring buffer: keeps last 5 seconds of audio (pre-roll)
    let mut audio_buffer = AudioRingBuffer::new(5.0, frame_length, sample_rate);

    // VAD state
    let mut vad_state = VadState::WaitingForVoice;
    let mut silence_frames: u32 = 0;
    
    // how many frames of silence before we consider speech ended
    // 1.5 seconds = 1.5 * (16000 / 512) ≈ 47 frames
    let silence_threshold: u32 = ((1.5 * sample_rate as f32) / frame_length as f32) as u32;
    
    voices::play_greet();
    // voices without recorded morning/day/evening/night greetings get a spoken line
    if let Some(line) = voices::greeting_line() {
        std::thread::spawn(move || {
            // after the greeting sound
            std::thread::sleep(std::time::Duration::from_millis(300));
            while jarvis_core::audio::is_speaking() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if let Err(e) = commands::runner::speak(&line) {
                warn!("Greeting failed: {}", e);
            }
        });
    }

    match recorder::start_recording() {
        Ok(_) => info!("Recording started. Microphone: {}", 
            recorder::get_audio_device_name(recorder::get_selected_microphone_index())),
        Err(_) => {
            error!("Cannot start recording.");
            return Err(());
        }
    }

    ipc::send(IpcEvent::Idle);

    let mut was_speaking = false;

    // ### WAKE WORD DETECTION LOOP
    'wake_word: loop {
        if should_stop() {
            info!("Stop signal received, shutting down...");
            voices::play_goodbye();
            ipc::send(IpcEvent::Stopping);
            break;
        }

        if let Ok(text) = text_cmd_rx.try_recv() {
            if !commands::runner::offer_phrase(&text.to_lowercase()) {
                process_text_command(&text, &rt);
            }
            continue 'wake_word;
        }

        // a command (e.g. started from the GUI) waits for speech: listen without the wake word
        if commands::runner::needs_voice() {
            ipc::send(IpcEvent::Listening);
            recognize_command(&mut frame_buffer, &rt, frame_length, sample_rate, false);
            vad_state = VadState::WaitingForVoice;
            silence_frames = 0;
            audio_buffer.clear();
            stt::reset_wake_recognizer();
            stt::reset_speech_recognizer();
            audio_processing::reset();
            ipc::send(IpcEvent::Idle);
            continue 'wake_word;
        }

        // the activation hotkey works like the wake word (and stops a reply being read aloud)
        if crate::hotkey::take_press() {
            info!("Hotkey: listening for a command");
            if audio::is_speaking() {
                audio::interrupt_speech();
            }
            ipc::send(IpcEvent::WakeWordDetected);
            stt::reset_wake_recognizer();
            stt::reset_speech_recognizer();
            audio_processing::reset();
            voices::play_reply();
            ipc::send(IpcEvent::Listening);
            recognize_command(&mut frame_buffer, &rt, frame_length, sample_rate, false);
            was_speaking = false;
            vad_state = VadState::WaitingForVoice;
            silence_frames = 0;
            audio_buffer.clear();
            stt::reset_wake_recognizer();
            stt::reset_speech_recognizer();
            audio_processing::reset();
            ipc::send(IpcEvent::Idle);
            continue 'wake_word;
        }

        // ignore the microphone while Jarvis itself is talking, except for the wake word
        // during a long reply: "Джарвис" stops the reply and listens for a new command
        if audio::is_speaking() {
            recorder::read_microphone(&mut frame_buffer);
            if !was_speaking {
                stt::reset_wake_recognizer();
            }
            was_speaking = true;
            if audio::is_reading_aloud() && listener::data_callback(&frame_buffer).is_some() {
                info!("Wake word while speaking: interrupting the reply");
                audio::interrupt_speech();
                ipc::send(IpcEvent::WakeWordDetected);
                stt::reset_wake_recognizer();
                stt::reset_speech_recognizer();
                audio_processing::reset();
                ipc::send(IpcEvent::Listening);
                recognize_command(&mut frame_buffer, &rt, frame_length, sample_rate, false);
                was_speaking = false;
                vad_state = VadState::WaitingForVoice;
                silence_frames = 0;
                audio_buffer.clear();
                stt::reset_wake_recognizer();
                stt::reset_speech_recognizer();
                audio_processing::reset();
                ipc::send(IpcEvent::Idle);
            }
            continue 'wake_word;
        }
        if was_speaking {
            was_speaking = false;
            vad_state = VadState::WaitingForVoice;
            silence_frames = 0;
            audio_buffer.clear();
            stt::reset_wake_recognizer();
            stt::reset_speech_recognizer();
            audio_processing::reset();
        }

        recorder::read_microphone(&mut frame_buffer);
        let processed = audio_processing::process(&frame_buffer);
        
        match vad_state {
            VadState::WaitingForVoice => {
                // always buffer audio
                audio_buffer.push(&frame_buffer);
                
                if processed.is_voice {
                    // voice started! flush buffer to Vosk
                    info!("VAD: Voice started, flushing {} buffered frames", audio_buffer.len());
                    
                    for buffered_frame in audio_buffer.drain_all() {
                        listener::data_callback(&buffered_frame);
                    }
                    
                    vad_state = VadState::VoiceActive;
                    silence_frames = 0;
                }
            }
            
            VadState::VoiceActive => {
                // dual-feed: speech recognizer gets frames in parallel with wake word detector
                let _ = stt::recognize(&frame_buffer, false);

                // feed to wake word detector
                if let Some(_keyword_index) = listener::data_callback(&frame_buffer) {
                    // WAKE WORD DETECTED!
                    info!("Wake word activated!");
                    ipc::send(IpcEvent::WakeWordDetected);
                    
                    stt::reset_wake_recognizer();
                    audio_processing::reset();

                    // brief sniff to keep feeding STT while transitioning
                    let sniff_frames = ((0.3 * sample_rate as f32) / frame_length as f32) as u32;
                    for _ in 0..sniff_frames {
                        recorder::read_microphone(&mut frame_buffer);
                        audio_processing::process(&frame_buffer);
                        stt::recognize(&frame_buffer, false);
                    }

                    ipc::send(IpcEvent::Listening);
                    recognize_command(&mut frame_buffer, &rt, frame_length, sample_rate, true);

                    // reset state after command
                    vad_state = VadState::WaitingForVoice;
                    silence_frames = 0;
                    audio_buffer.clear();
                    stt::reset_wake_recognizer();
                    stt::reset_speech_recognizer(); // NOW reset, after command is done
                    audio_processing::reset();
                    ipc::send(IpcEvent::Idle);
                    
                    continue 'wake_word;
                }
                
                // track silence
                if processed.is_voice {
                    silence_frames = 0;
                } else {
                    silence_frames += 1;
                    
                    if silence_frames > silence_threshold {
                        debug!("VAD: Silence timeout, returning to wait state");
                        vad_state = VadState::WaitingForVoice;
                        silence_frames = 0;
                        stt::reset_wake_recognizer();
                        stt::reset_speech_recognizer(); // reset since we were dual-feeding
                    }
                }
            }
        }
    }

    recorder::stop_recording().ok();
    ipc::send(IpcEvent::Stopping);

    Ok(())
}


// Voice recognition for command after wake word
fn recognize_command(
    frame_buffer: &mut [i16],
    rt: &tokio::runtime::Runtime,
    frame_length: usize,
    sample_rate: usize,
    prefed_audio: bool
) {
    listen_for_commands(frame_buffer, rt, frame_length, sample_rate, prefed_audio);
    // conversation mode only lives while the microphone stays open
    conversation::stop();
}

fn listen_for_commands(
    frame_buffer: &mut [i16],
    rt: &tokio::runtime::Runtime,
    frame_length: usize,
    sample_rate: usize,
    prefed_audio: bool
) {
    let mut audio_buffer = AudioRingBuffer::new(2.0, frame_length, sample_rate);
    let mut vad_state = if prefed_audio {
        VadState::VoiceActive
    } else {
        VadState::WaitingForVoice
    };
    let mut silence_frames: u32 = 0;
    let mut start = SystemTime::now();
    let mut first_recognition = prefed_audio;
    let mut was_speaking = false;
    
    // longer silence threshold for commands (user might pause to think)
    // 5 seconds
    let silence_threshold: u32 = ((5.0 * sample_rate as f32) / frame_length as f32) as u32;
    
    loop {
        if crate::should_stop() {
            return;
        }

        // ignore the microphone while Jarvis itself is talking (reply sound, spoken answer)
        if audio::is_speaking() {
            recorder::read_microphone(frame_buffer);
            conversation::touch();
            was_speaking = true;
            silence_frames = 0;
            start = SystemTime::now();
            continue;
        }
        if was_speaking {
            was_speaking = false;
            vad_state = VadState::WaitingForVoice;
            audio_buffer.clear();
            stt::reset_speech_recognizer();
            audio_processing::reset();
        }
        
        recorder::read_microphone(frame_buffer);
        let processed = audio_processing::process(frame_buffer);
        
        match vad_state {
            VadState::WaitingForVoice => {
                audio_buffer.push(frame_buffer);
                
                if processed.is_voice {
                    // flush buffer to STT
                    for buffered_frame in audio_buffer.drain_all() {
                        stt::recognize(&buffered_frame, false);
                    }
                    vad_state = VadState::VoiceActive;
                    silence_frames = 0;
                } else {
                    silence_frames += 1;
                    
                    if silence_frames > silence_threshold {
                        if commands::runner::needs_voice() || conversation_goes_on() {
                            silence_frames = 0;
                            start = SystemTime::now();
                        } else {
                            info!("Long silence detected, returning to wake word mode.");
                            return;
                        }
                    }
                }
            }
            
            VadState::VoiceActive => {
                // feed to STT
                if let Some(mut recognized_voice) = stt::recognize(frame_buffer, false) {
                    info!("Recognized voice: {}", recognized_voice);
                    
                    ipc::send(IpcEvent::SpeechRecognized {
                        text: recognized_voice.clone(),
                    });
                    
                    recognized_voice = recognized_voice.to_lowercase();

                    // a running command asked for the next phrase ("wait for phrase", "aim cursor")
                    if commands::runner::offer_phrase(recognized_voice.trim()) {
                        first_recognition = false;
                        stt::reset_speech_recognizer();
                        vad_state = VadState::WaitingForVoice;
                        silence_frames = 0;
                        start = SystemTime::now();
                        audio_buffer.clear();
                        ipc::send(IpcEvent::Listening);
                        continue;
                    }
                    
                    // check if wake word repeated (reactivate)
                    let wake_phrases = config::get_wake_phrases(&i18n::get_language());
                    let contains_wake = wake_phrases.iter().any(|wp| recognized_voice.contains(wp));

                    if contains_wake {
                        // strip the wake word
                        let mut remaining = recognized_voice.clone();
                        for wp in wake_phrases {
                            remaining = remaining.replace(wp, "");
                        }
                        let remaining = remaining.trim();

                        if remaining.is_empty() {
                            if first_recognition {
                                // leftover wake word from dual-feed, just discard it
                                info!("Discarding initial wake word from prefed audio");
                                first_recognition = false;
                                stt::reset_speech_recognizer();
                                voices::play_reply();
                                vad_state = VadState::WaitingForVoice;
                                silence_frames = 0;
                                start = SystemTime::now();
                                audio_buffer.clear();
                                continue;
                            }

                            // just wake word, no command - reactivate
                            info!("Wake word repeated during chaining, reactivating...");
                            voices::play_reply();
                            stt::reset_speech_recognizer();
                            ipc::send(IpcEvent::Listening);
                            
                            vad_state = VadState::WaitingForVoice;
                            silence_frames = 0;
                            start = SystemTime::now();
                            audio_buffer.clear();
                            continue;
                        } else {
                            // wake word + command in one phrase - execute the command part
                            info!("Wake word + command during chaining: '{}'", remaining);
                            recognized_voice = remaining.to_string();
                            // fall through to command execution below
                        }
                    }

                    first_recognition = false;
                    conversation::touch();

                    // "давай поговорим" / "хватит": switch conversation mode
                    let lang = i18n::get_language();
                    match conversation::detect(&recognized_voice, &lang, config::get_wake_phrases(&lang)) {
                        Some(conversation::Switch::Start) => {
                            ipc::send(IpcEvent::Idle);
                            if !jarvis_core::ai::current_config().is_configured() {
                                say_line("no_ai");
                                return;
                            }
                            conversation::start();
                            say_line("start");
                            stt::reset_speech_recognizer();
                            vad_state = VadState::WaitingForVoice;
                            silence_frames = 0;
                            start = SystemTime::now();
                            audio_buffer.clear();
                            ipc::send(IpcEvent::Listening);
                            continue;
                        }
                        Some(conversation::Switch::Stop) if conversation::is_active() => {
                            conversation::stop();
                            say_line("stop");
                            ipc::send(IpcEvent::Idle);
                            return;
                        }
                        _ => {}
                    }

                    // filter activation phrases
                    // for tbr in config::ASSISTANT_PHRASES_TBR {
                    //     recognized_voice = recognized_voice.replace(tbr, "");
                    // }
                    for tbr in config::get_phrases_to_remove(&i18n::get_language()) {
                        recognized_voice = recognized_voice.replace(tbr, "");
                    }

                    recognized_voice = recognized_voice.trim().to_string();
                    
                    if recognized_voice.len() < 5 {
                        debug!("Ignoring too short recognition: '{}'", recognized_voice);
                        continue;
                    }

                    if recognized_voice.is_empty() {
                        continue;
                    }
                    
                    // execute command and check if we should chain
                    let should_chain = execute_command(&recognized_voice, rt);
                    
                    if should_chain || conversation::is_active() {
                        // chain: reset and continue listening
                        info!("Chaining enabled, continuing to listen...");
                        stt::reset_speech_recognizer();
                        vad_state = VadState::WaitingForVoice;
                        silence_frames = 0;
                        start = SystemTime::now();
                        audio_buffer.clear();
                        ipc::send(IpcEvent::Listening);
                        continue;
                    } else {
                        // no chain: return to wake word
                        info!("No chain, returning to wake word mode.");
                        return;
                    }
                }
                
                // track silence
                if processed.is_voice {
                    silence_frames = 0;
                } else {
                    silence_frames += 1;
                    
                    if silence_frames > silence_threshold {
                        if commands::runner::needs_voice() || conversation_goes_on() {
                            silence_frames = 0;
                            start = SystemTime::now();
                        } else {
                            info!("Long silence detected, returning to wake word mode.");
                            return;
                        }
                    }
                }
            }
        }
        
        // timeout
        if let Ok(elapsed) = start.elapsed() {
            if elapsed > config::CMS_WAIT_DELAY
                && (commands::runner::needs_voice() || conversation_goes_on())
            {
                start = SystemTime::now();
            } else if elapsed > config::CMS_WAIT_DELAY {
                info!("Command timeout, returning to wake word mode.");
                return;
            }
        }
    }
}


fn process_text_command(text: &str, rt: &tokio::runtime::Runtime) {
    info!("Processing text command: {}", text);
    
    ipc::send(IpcEvent::SpeechRecognized { text: text.to_string() });
    
    let mut filtered = text.to_lowercase();
    // for tbr in config::ASSISTANT_PHRASES_TBR {
    //     filtered = filtered.replace(tbr, "");
    // }
    for tbr in config::get_phrases_to_remove(&i18n::get_language()) {
        filtered = filtered.replace(tbr, "");
    }

    let filtered = filtered.trim();
    
    if filtered.is_empty() {
        ipc::send(IpcEvent::Idle);
        return;
    }
    
    // text commands never chain
    execute_command(filtered, rt);
}


// Execute command, returns true if chaining should continue
fn execute_command(text: &str, rt: &tokio::runtime::Runtime) -> bool {
    let commands_list = commands::list();
    if commands_list.is_empty() {
        ipc::send(IpcEvent::Error { message: "Commands not loaded".to_string() });
        ipc::send(IpcEvent::Idle);
        return false;
    }
    
    let cmd_result = if let Some((intent_id, confidence)) = 
        rt.block_on(intent::classify(text)) 
    {
        info!("Intent recognized: {} (confidence: {:.2})", intent_id, confidence);
        intent::get_command_by_intent(&commands_list, &intent_id)
    } else {
        info!("Intent not recognized, trying levenshtein fallback...");
        commands::fetch_command(text, &commands_list)
    };
    
    if let Some((cmd_path, cmd_config)) = cmd_result {
        info!("Command found: {:?}", cmd_path);
        
        // extract slots if needed
        let extracted_slots = if !cmd_config.slots.is_empty() {
            let s = slots::extract(text, &cmd_config.slots);
            if !s.is_empty() {
                info!("Extracted slots: {:?}", s);
            }
            Some(s)
        } else {
            None
        };

        match commands::execute_command(&cmd_path, &cmd_config, Some(&text), extracted_slots.as_ref()) {
            Ok(chain) => {
                info!("Command executed successfully");
                // voices::play_ok();
                voices::play_random_from(cmd_config.get_sounds(&i18n::get_language()).as_slice());
                ipc::send(IpcEvent::CommandExecuted {
                    id: cmd_config.id.clone(),
                    success: true,
                });
                ipc::send(IpcEvent::Idle);
                return chain; // return chain status from command
            }
            Err(msg) => {
                error!("Error executing command: {}", msg);
                voices::play_error();
                ipc::send(IpcEvent::CommandExecuted {
                    id: cmd_config.id.clone(),
                    success: false,
                });
                ipc::send(IpcEvent::Error { message: msg.to_string() });
            }
        }
    } else if jarvis_core::ai::fallback_enabled()
        || (conversation::is_active() && jarvis_core::ai::current_config().is_configured())
    {
        info!("No command found, asking AI: {}", text);
        ask_ai(text.to_string());
    } else {
        info!("No command found for: {}", text);
        voices::play_not_found();
        ipc::send(IpcEvent::Error { 
            message: format!("Command not found: {}", text) 
        });
    }
    
    ipc::send(IpcEvent::Idle);
    false // no chain on error or not found
}


/// Answer an unknown phrase with AI and read the answer aloud (in the background,
/// so the microphone loop keeps running).
fn ask_ai(question: String) {
    std::thread::spawn(move || match jarvis_core::ai::chat(&question) {
        Ok(answer) => {
            info!("AI answer: {}", answer);
            ipc::send(IpcEvent::AiAnswer { question: question.clone(), text: answer.clone() });
            if let Err(e) = commands::runner::speak(&jarvis_core::ai::for_speech(&answer)) {
                error!("Cannot speak the AI answer: {}", e);
            }
        }
        Err(e) => {
            error!("{}", e);
            voices::play_error();
            ipc::send(IpcEvent::Error { message: e });
        }
    });
}

/// In conversation mode silence doesn't end listening, until the idle limit.
fn conversation_goes_on() -> bool {
    if !conversation::is_active() {
        return false;
    }
    if conversation::idle_expired() {
        info!("Conversation idle for too long, back to wake word mode.");
        conversation::stop();
        say_line("idle");
        return false;
    }
    true
}

/// Say a conversation mode line in the background.
fn say_line(what: &'static str) {
    let text = conversation::line(&i18n::get_language(), what);
    std::thread::spawn(move || {
        if let Err(e) = commands::runner::speak(text) {
            warn!("Cannot say the conversation line: {}", e);
        }
    });
}

pub fn close(code: i32) {
    info!("Closing application.");
    voices::play_goodbye();
    ipc::send(IpcEvent::Stopping);
    std::process::exit(code);
}
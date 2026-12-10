//! 固定 Windows x64 ConDrv wire ABI；來源 f88b209f1e57e1d8ca35977260c3cddacccaeb31
//! dep/Console/condrv.h、conmsgl1.h；授權見 ../LICENSE.upstream。
#![forbid(unsafe_code)]

use std::io;

pub(crate) const DESCRIPTOR_SIZE: usize = 40;
pub(crate) const MAX_PAYLOAD: u32 = 65536;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Tokens {
    pub(crate) process: u64,
    pub(crate) input: u64,
    pub(crate) output: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Descriptor {
    pub(crate) id: u64,
    pub(crate) process: u64,
    pub(crate) object: u64,
    pub(crate) function: u32,
    pub(crate) input: u32,
    pub(crate) output: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Command<'a> {
    Connect,
    Disconnect,
    Close,
    RawWrite(&'a [u8]),
    GetCodePage { arguments: [u8; 8] },
    GetMode,
    WriteConsole { arguments: [u8; 8], data: &'a [u8] },
    Unsupported,
}

#[derive(Debug)]
pub(crate) struct Request<'a> {
    pub(crate) descriptor: Descriptor,
    pub(crate) command: Command<'a>,
}

#[derive(Debug)]
pub(crate) struct Reply<'a> {
    pub(crate) id: u64,
    pub(crate) status: u32,
    pub(crate) information: usize,
    pub(crate) data: &'a [u8],
}

fn require(valid: bool) -> io::Result<()> {
    if valid {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid ConDrv request or reply bounds",
        ))
    }
}

impl Descriptor {
    pub(crate) fn decode(packet: &[u8]) -> io::Result<Self> {
        require(
            (DESCRIPTOR_SIZE..=DESCRIPTOR_SIZE + MAX_PAYLOAD as usize).contains(&packet.len()),
        )?;
        // 固定 x64 ABI 以 bytes 解碼，唔依賴接收 buffer alignment 或本機指標。
        let value = Self {
            id: u64::from_le_bytes(packet[0..8].try_into().unwrap()),
            process: u64::from_le_bytes(packet[8..16].try_into().unwrap()),
            object: u64::from_le_bytes(packet[16..24].try_into().unwrap()),
            function: u32::from_le_bytes(packet[24..28].try_into().unwrap()),
            input: u32::from_le_bytes(packet[28..32].try_into().unwrap()),
            output: u32::from_le_bytes(packet[32..36].try_into().unwrap()),
        };
        require(
            value.input <= MAX_PAYLOAD && value.output <= MAX_PAYLOAD && packet[36..40] == [0; 4],
        )?;
        Ok(value)
    }

    pub(crate) fn input_range(self, offset: u32, length: usize) -> io::Result<u32> {
        let length = u32::try_from(length).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "ConDrv input length overflow")
        })?;
        require(self.input <= MAX_PAYLOAD && length <= MAX_PAYLOAD)?;
        require(
            offset
                .checked_add(length)
                .is_some_and(|end| end <= self.input),
        )?;
        Ok(length)
    }

    pub(crate) fn request(self, payload: &[u8], tokens: Tokens) -> io::Result<Request<'_>> {
        require(
            self.input <= MAX_PAYLOAD
                && self.output <= MAX_PAYLOAD
                && payload.len() == self.input as usize,
        )?;
        let command = match self.function {
            1 => {
                require(self.input == 1340 && self.output == 24)?;
                for (offset, capacity) in [(34, 522), (558, 256), (816, 522)] {
                    let length =
                        u16::from_le_bytes([payload[offset], payload[offset + 1]]) as usize;
                    require(length.is_multiple_of(2) && length <= capacity - 2)?;
                    require(payload[offset + 2 + length..offset + 4 + length] == [0, 0])?;
                }
                Command::Connect
            }
            2 => {
                require(self.input == 0 && self.output == 0)?;
                Command::Disconnect
            }
            4 => {
                require(
                    self.input == 0
                        && self.output == 0
                        && [tokens.input, tokens.output].contains(&self.object),
                )?;
                Command::Close
            }
            5 => {
                require(self.output == 0 && self.object == tokens.output)?;
                Command::RawWrite(payload)
            }
            7 => {
                require(payload.len() >= 8)?;
                let api = u32::from_le_bytes(payload[..4].try_into().unwrap());
                let size = u32::from_le_bytes(payload[4..8].try_into().unwrap());
                match api {
                    0x01000000 => {
                        require(
                            size == 8 && self.input == 16 && self.output == 8 && self.object == 0,
                        )?;
                        let arguments: [u8; 8] = payload[8..16].try_into().unwrap();
                        require(arguments[4] <= 1)?;
                        Command::GetCodePage { arguments }
                    }
                    0x01000001 => {
                        require(
                            size == 4
                                && self.input == 12
                                && self.output == 4
                                && [tokens.input, tokens.output].contains(&self.object),
                        )?;
                        Command::GetMode
                    }
                    0x01000006 => {
                        require(
                            size == 8
                                && self.input >= 16
                                && self.output == 8
                                && self.object == tokens.output,
                        )?;
                        let arguments: [u8; 8] = payload[8..16].try_into().unwrap();
                        let data = &payload[16..];
                        require(
                            arguments[4] <= 1
                                && (arguments[4] == 0 || data.len().is_multiple_of(2)),
                        )?;
                        Command::WriteConsole { arguments, data }
                    }
                    0x01000008 => {
                        require(
                            size == 2 && self.input == 10 && self.output == 2 && self.object == 0,
                        )?;
                        Command::Unsupported
                    }
                    0x02000007 => {
                        require(
                            size == 92
                                && self.input == 100
                                && self.output == 92
                                && self.object == tokens.output,
                        )?;
                        Command::Unsupported
                    }
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::Unsupported,
                            "unsupported Console API",
                        ));
                    }
                }
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "unsupported ConDrv function",
                ));
            }
        };
        Ok(Request {
            descriptor: self,
            command,
        })
    }

    pub(crate) fn error_reply(self, status: u32) -> io::Result<Reply<'static>> {
        require(status & 0x80000000 != 0)?;
        Ok(Reply {
            id: self.id,
            status,
            information: 0,
            data: &[],
        })
    }
}

impl Request<'_> {
    pub(crate) fn reply<'a>(
        &self,
        status: u32,
        information: usize,
        data: &'a [u8],
    ) -> io::Result<Reply<'a>> {
        require(
            data.len() <= self.descriptor.output as usize && data.len() <= MAX_PAYLOAD as usize,
        )?;
        let failure = status & 0x80000000 != 0;
        if !(failure && information == 0 && data.is_empty()) {
            require(match &self.command {
                Command::Connect => !failure && data.len() == 24 && information == 24,
                Command::Disconnect | Command::Close => {
                    !failure && data.is_empty() && information == 0
                }
                Command::RawWrite(payload) => data.is_empty() && information <= payload.len(),
                Command::GetCodePage { .. } => !failure && data.len() == 8 && information == 0,
                Command::GetMode => !failure && data.len() == 4 && information == 0,
                Command::WriteConsole {
                    arguments,
                    data: payload,
                } => {
                    // Information 係消耗嘅 input bytes，唔係 reply buffer 長度；錯誤亦可有 partial progress。
                    data.len() == 8
                        && information <= payload.len()
                        && u32::from_le_bytes(data[..4].try_into().unwrap()) as usize == information
                        && (arguments[4] == 0 || information.is_multiple_of(2))
                }
                Command::Unsupported => false,
            })?;
        }
        Ok(Reply {
            id: self.descriptor.id,
            status,
            information,
            data,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_TOKENS: Tokens = Tokens {
        process: 1,
        input: 2,
        output: 3,
    };

    fn descriptor(function: u32, input: u32, output: u32, object: u64) -> Descriptor {
        Descriptor {
            id: 41,
            process: TEST_TOKENS.process,
            object,
            function,
            input,
            output,
        }
    }

    fn packet(value: Descriptor) -> [u8; DESCRIPTOR_SIZE] {
        let mut bytes = [0; DESCRIPTOR_SIZE];
        bytes[0..8].copy_from_slice(&value.id.to_le_bytes());
        bytes[8..16].copy_from_slice(&value.process.to_le_bytes());
        bytes[16..24].copy_from_slice(&value.object.to_le_bytes());
        bytes[24..28].copy_from_slice(&value.function.to_le_bytes());
        bytes[28..32].copy_from_slice(&value.input.to_le_bytes());
        bytes[32..36].copy_from_slice(&value.output.to_le_bytes());
        bytes
    }

    fn api_payload(api: u32, arguments: &[u8], data: &[u8]) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&api.to_le_bytes());
        payload.extend_from_slice(&(arguments.len() as u32).to_le_bytes());
        payload.extend_from_slice(arguments);
        payload.extend_from_slice(data);
        payload
    }

    fn invalid<T>(result: io::Result<T>) {
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData));
    }

    fn unsupported<T>(result: io::Result<T>) {
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::Unsupported));
    }

    #[test]
    fn rust_console_requests_reject_invalid_lengths() {
        let value = descriptor(7, 12, 4, TEST_TOKENS.output);
        let bytes = packet(value);
        for length in 0..DESCRIPTOR_SIZE {
            invalid(Descriptor::decode(&bytes[..length]));
        }
        for value in [
            Descriptor {
                input: MAX_PAYLOAD + 1,
                ..value
            },
            Descriptor {
                output: MAX_PAYLOAD + 1,
                ..value
            },
        ] {
            invalid(Descriptor::decode(&packet(value)));
        }
        let mut reserved = bytes;
        reserved[36] = 1;
        invalid(Descriptor::decode(&reserved));
        let mut oversized = bytes.to_vec();
        oversized.resize(DESCRIPTOR_SIZE + MAX_PAYLOAD as usize + 1, 0);
        invalid(Descriptor::decode(&oversized));

        let payload = api_payload(0x01000001, &[0; 4], &[]);
        for length in 0..payload.len() {
            invalid(value.request(&payload[..length], TEST_TOKENS));
        }
        for length in 0..8 {
            invalid(
                descriptor(7, length as u32, 4, TEST_TOKENS.output)
                    .request(&payload[..length], TEST_TOKENS),
            );
        }
        let mut extra = payload.clone();
        extra.push(0);
        invalid(value.request(&extra, TEST_TOKENS));
        for value in [
            Descriptor { input: 11, ..value },
            Descriptor { output: 3, ..value },
            Descriptor {
                output: MAX_PAYLOAD + 1,
                ..value
            },
        ] {
            invalid(value.request(&payload, TEST_TOKENS));
        }
        for size in [0u32, 3, 5, u32::MAX] {
            let mut malformed = payload.clone();
            malformed[4..8].copy_from_slice(&size.to_le_bytes());
            invalid(value.request(&malformed, TEST_TOKENS));
        }
        assert!(matches!(
            value.request(&payload, TEST_TOKENS).unwrap().command,
            Command::GetMode
        ));
    }

    #[test]
    fn descriptor_decodes_unaligned_bytes_and_bounded_inline_data() {
        let value = Descriptor {
            id: 0x0102030405060708,
            process: 0x1112131415161718,
            object: 0x2122232425262728,
            ..descriptor(7, 12, 4, TEST_TOKENS.output)
        };
        let mut unaligned = vec![0xff];
        unaligned.extend_from_slice(&packet(value));
        let decoded = Descriptor::decode(&unaligned[1..]).unwrap();
        assert_eq!(decoded.id, value.id);
        assert_eq!(decoded.process, value.process);
        assert_eq!(decoded.object, value.object);
        assert_eq!(
            (decoded.function, decoded.input, decoded.output),
            (7, 12, 4)
        );
        let maximum = Descriptor {
            input: MAX_PAYLOAD,
            output: MAX_PAYLOAD,
            ..value
        };
        assert!(Descriptor::decode(&packet(maximum)).is_ok());
        unaligned.resize(1 + DESCRIPTOR_SIZE + MAX_PAYLOAD as usize, 0);
        assert!(Descriptor::decode(&unaligned[1..]).is_ok());
    }

    #[test]
    fn input_ranges_reject_overflow_before_native_conversion() {
        let value = descriptor(5, MAX_PAYLOAD, 0, TEST_TOKENS.output);
        assert_eq!(
            value.input_range(0, MAX_PAYLOAD as usize).unwrap(),
            MAX_PAYLOAD
        );
        assert_eq!(value.input_range(MAX_PAYLOAD, 0).unwrap(), 0);
        for (offset, length) in [
            (MAX_PAYLOAD, 1),
            (MAX_PAYLOAD + 1, 0),
            (u32::MAX, 1),
            (0, usize::MAX),
            (0, MAX_PAYLOAD as usize + 1),
        ] {
            invalid(value.input_range(offset, length));
        }
        invalid(
            Descriptor {
                input: u32::MAX,
                ..value
            }
            .input_range(0, 0),
        );
    }

    #[test]
    fn requests_reject_unknown_and_wrong_kind_object_tokens() {
        let mode = descriptor(7, 12, 4, TEST_TOKENS.input);
        let payload = api_payload(0x01000001, &[0; 4], &[]);
        for object in [0, u64::MAX, TEST_TOKENS.output + 1] {
            invalid(Descriptor { object, ..mode }.request(&payload, TEST_TOKENS));
        }
        invalid(descriptor(5, 0, 0, TEST_TOKENS.input).request(&[], TEST_TOKENS));
        invalid(descriptor(4, 0, 0, u64::MAX).request(&[], TEST_TOKENS));
    }

    #[test]
    fn requests_validate_objects_against_the_attached_client_tokens() {
        let first = Tokens {
            process: 11,
            input: 12,
            output: 13,
        };
        let second = Tokens {
            process: 21,
            input: 22,
            output: 23,
        };
        for (function, payload, output, input_object) in [
            (4, vec![], 0, true),
            (4, vec![], 0, false),
            (5, vec![0x41], 0, false),
            (7, api_payload(0x01000001, &[0; 4], &[]), 4, true),
            (7, api_payload(0x01000001, &[0; 4], &[]), 4, false),
            (7, api_payload(0x01000006, &[0; 8], &[0x41]), 8, false),
            (7, api_payload(0x02000007, &[0; 92], &[]), 92, false),
        ] {
            let value = Descriptor {
                process: first.process,
                ..descriptor(
                    function,
                    payload.len() as u32,
                    output,
                    if input_object {
                        first.input
                    } else {
                        first.output
                    },
                )
            };
            assert!(value.request(&payload, first).is_ok());
            invalid(value.request(&payload, second));
            let value = Descriptor {
                process: second.process,
                object: if input_object {
                    second.input
                } else {
                    second.output
                },
                ..value
            };
            assert!(value.request(&payload, second).is_ok());
            invalid(value.request(&payload, first));
        }
        for tokens in [first, second] {
            for (api, size) in [(0x01000000, 8), (0x01000008, 2)] {
                let payload = api_payload(api, &vec![0; size], &[]);
                let value = Descriptor {
                    process: tokens.process,
                    ..descriptor(7, payload.len() as u32, size as u32, 0)
                };
                assert!(value.request(&payload, tokens).is_ok());
                invalid(
                    Descriptor {
                        object: tokens.output,
                        ..value
                    }
                    .request(&payload, tokens),
                );
            }
        }
    }

    #[test]
    fn unknown_opcode_layer_and_abi_are_explicit_failures() {
        for function in [0, 3, 6, 8, u32::MAX] {
            unsupported(descriptor(function, 0, 0, TEST_TOKENS.output).request(&[], TEST_TOKENS));
        }
        for api in [0u32, 0x00000001, 0x04000000, 0x01ffffff, u32::MAX] {
            let payload = api_payload(api, &[0; 4], &[]);
            unsupported(
                descriptor(7, payload.len() as u32, 4, TEST_TOKENS.output)
                    .request(&payload, TEST_TOKENS),
            );
        }
        for (api, length, object) in [(0x01000008, 2, 0), (0x02000007, 92, TEST_TOKENS.output)] {
            let payload = api_payload(api, &vec![0; length], &[]);
            let value = descriptor(7, payload.len() as u32, length as u32, object);
            let request = value.request(&payload, TEST_TOKENS).unwrap();
            assert!(matches!(request.command, Command::Unsupported));
            assert!(request.reply(0xc00000bb, 0, &[]).is_ok());
            invalid(request.reply(0, 0, &[]));
            invalid(
                Descriptor {
                    output: length as u32 + 1,
                    ..value
                }
                .request(&payload, TEST_TOKENS),
            );
            invalid(
                Descriptor {
                    input: payload.len() as u32 - 1,
                    ..value
                }
                .request(&payload, TEST_TOKENS),
            );
            invalid(
                Descriptor {
                    object: if object == 0 {
                        TEST_TOKENS.output
                    } else {
                        TEST_TOKENS.input
                    },
                    ..value
                }
                .request(&payload, TEST_TOKENS),
            );
        }
    }

    #[test]
    fn connect_strings_require_bounded_even_lengths_and_terminators() {
        let value = descriptor(1, 1340, 24, 202);
        let payload = [0; 1340];
        assert!(matches!(
            value.request(&payload, TEST_TOKENS).unwrap().command,
            Command::Connect
        ));
        for (offset, capacity) in [(34, 522), (558, 256), (816, 522)] {
            for length in [1, capacity, u16::MAX as usize] {
                let mut malformed = payload;
                malformed[offset..offset + 2].copy_from_slice(&(length as u16).to_le_bytes());
                invalid(value.request(&malformed, TEST_TOKENS));
            }
            let mut maximum = payload;
            let length = capacity - 2;
            maximum[offset..offset + 2].copy_from_slice(&(length as u16).to_le_bytes());
            maximum[offset + 2..offset + 2 + length].fill(0x41);
            assert!(value.request(&maximum, TEST_TOKENS).is_ok());
            maximum[offset + 2 + length] = 1;
            invalid(value.request(&maximum, TEST_TOKENS));
            let mut missing_terminator = payload;
            missing_terminator[offset + 2] = 1;
            invalid(value.request(&missing_terminator, TEST_TOKENS));
        }
        invalid(
            Descriptor {
                output: 23,
                ..value
            }
            .request(&payload, TEST_TOKENS),
        );
        invalid(descriptor(2, 1, 0, 0).request(&[0], TEST_TOKENS));
        invalid(descriptor(2, 0, 1, 0).request(&[], TEST_TOKENS));
    }

    #[test]
    fn write_and_codepage_decode_only_valid_encoding_shapes() {
        for unicode in [0, 1] {
            let mut arguments = [0; 8];
            arguments[..4].copy_from_slice(&u32::MAX.to_le_bytes());
            arguments[4] = unicode;
            let payload = api_payload(0x01000006, &arguments, &[0x41, 0]);
            let request = descriptor(7, payload.len() as u32, 8, TEST_TOKENS.output)
                .request(&payload, TEST_TOKENS)
                .unwrap();
            match request.command {
                Command::WriteConsole {
                    arguments: decoded,
                    data,
                } => {
                    assert_eq!(decoded, arguments);
                    assert_eq!(data, &[0x41, 0]);
                }
                _ => panic!("expected WriteConsole"),
            }
        }
        for (unicode, data) in [(1, &[0x41][..]), (2, &[0x41, 0][..])] {
            let mut arguments = [0; 8];
            arguments[4] = unicode;
            let payload = api_payload(0x01000006, &arguments, data);
            invalid(
                descriptor(7, payload.len() as u32, 8, TEST_TOKENS.output)
                    .request(&payload, TEST_TOKENS),
            );
        }
        let truncated = api_payload(0x01000006, &[0; 8], &[]);
        invalid(descriptor(7, 15, 8, TEST_TOKENS.output).request(&truncated[..15], TEST_TOKENS));
        for direction in [0, 1, 2] {
            let mut arguments = [0; 8];
            arguments[4] = direction;
            let payload = api_payload(0x01000000, &arguments, &[]);
            let result = descriptor(7, 16, 8, 0).request(&payload, TEST_TOKENS);
            invalid(descriptor(7, 15, 8, 0).request(&payload, TEST_TOKENS));
            invalid(descriptor(7, 16, 8, TEST_TOKENS.output).request(&payload, TEST_TOKENS));
            if direction == 2 {
                invalid(result);
            } else {
                assert!(matches!(
                    result.unwrap().command,
                    Command::GetCodePage { .. }
                ));
            }
        }
    }

    #[test]
    fn replies_bound_payload_and_information_by_operation() {
        let connect = descriptor(1, 1340, 24, 202)
            .request(&[0; 1340], TEST_TOKENS)
            .unwrap();
        let reply = connect.reply(0, 24, &[0; 24]).unwrap();
        assert_eq!(
            (reply.id, reply.status, reply.information, reply.data.len()),
            (41, 0, 24, 24)
        );
        invalid(connect.reply(0, 23, &[0; 24]));
        invalid(connect.reply(0, 24, &[0; 23]));
        invalid(connect.reply(0, 24, &[0; 25]));
        invalid(connect.reply(0xc00000bb, 24, &[0; 24]));
        assert!(connect.reply(0xc00000bb, 0, &[]).is_ok());

        for (api, arguments, output, object) in [
            (0x01000001, vec![0; 4], 4, TEST_TOKENS.input),
            (0x01000000, vec![0; 8], 8, 0),
        ] {
            let payload = api_payload(api, &arguments, &[]);
            let request = descriptor(7, payload.len() as u32, output, object)
                .request(&payload, TEST_TOKENS)
                .unwrap();
            assert!(request.reply(0, 0, &arguments).is_ok());
            invalid(request.reply(0, 1, &arguments));
            invalid(request.reply(0, 0, &[]));
            assert!(request.reply(0xc00000bb, 0, &[]).is_ok());
        }

        for function in [2, 4] {
            let request = descriptor(function, 0, 0, TEST_TOKENS.output)
                .request(&[], TEST_TOKENS)
                .unwrap();
            assert!(request.reply(0, 0, &[]).is_ok());
            invalid(request.reply(0, 1, &[]));
            invalid(request.reply(0, 0, &[0]));
        }

        let request = descriptor(5, 3, 0, TEST_TOKENS.output)
            .request(&[1, 2, 3], TEST_TOKENS)
            .unwrap();
        for status in [0, 0xc00000bb] {
            assert!(request.reply(status, 2, &[]).is_ok());
            invalid(request.reply(status, 4, &[]));
            invalid(request.reply(status, 2, &[0]));
        }
        invalid(request.reply(0, usize::MAX, &[]));
        let mut arguments = [0; 8];
        arguments[4] = 1;
        let payload = api_payload(0x01000006, &arguments, &[0x41, 0, 0x42, 0]);
        let request = descriptor(7, payload.len() as u32, 8, TEST_TOKENS.output)
            .request(&payload, TEST_TOKENS)
            .unwrap();
        arguments[..4].copy_from_slice(&2u32.to_le_bytes());
        for status in [0, 0xc00000bb] {
            assert!(request.reply(status, 2, &arguments).is_ok());
            invalid(request.reply(status, 1, &arguments));
            invalid(request.reply(status, 4, &arguments));
            invalid(request.reply(status, 2, &arguments[..7]));
        }
        arguments[..4].copy_from_slice(&5u32.to_le_bytes());
        invalid(request.reply(0, 5, &arguments));
        assert!(request.reply(0xc00000bb, 0, &[]).is_ok());
        // NumBytes 已相符，獨立驗證 Unicode partial progress 必須係完整 UTF-16 units。
        arguments[..4].copy_from_slice(&1u32.to_le_bytes());
        for status in [0, 0xc00000bb] {
            invalid(request.reply(status, 1, &arguments));
        }
        arguments[4] = 0;
        let payload = api_payload(0x01000006, &arguments, &[0; 16]);
        let request = descriptor(7, payload.len() as u32, 8, TEST_TOKENS.output)
            .request(&payload, TEST_TOKENS)
            .unwrap();
        assert!(request.reply(0xc00000bb, 1, &arguments).is_ok());
        // 有效消耗量可以大過 8-byte reply，但唔可以超過 input payload。
        arguments[..4].copy_from_slice(&16u32.to_le_bytes());
        assert!(request.reply(0, 16, &arguments).is_ok());
    }

    #[test]
    fn descriptor_error_replies_have_only_failure_metadata() {
        let value = descriptor(7, 0, 0, 0);
        for status in [0, 1, 0x7fffffff] {
            invalid(value.error_reply(status));
        }
        let reply = value.error_reply(0xc00000bb).unwrap();
        assert_eq!(reply.id, value.id);
        assert_eq!(reply.status, 0xc00000bb);
        assert_eq!(reply.information, 0);
        assert!(reply.data.is_empty());
    }
}

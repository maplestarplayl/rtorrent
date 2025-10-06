use std::collections::BTreeMap;

pub type ParseResult<'a> = Result<(Bencode<'a>, usize), String>;

#[derive(Debug, PartialEq, Eq)]
pub enum Bencode<'a> {
    Int(i64),
    String(&'a str),
    Bytes(&'a [u8]),
    List(Vec<Bencode<'a>>),
    Dict {
        data: BTreeMap<&'a str, Bencode<'a>>,
        start: usize,
        end: usize,
    },
}

impl<'a> Bencode<'a> {
    pub fn expect_int(&self) -> i64 {
        if let Bencode::Int(v) = self {
            *v
        } else {
            panic!("Expected Int")
        }
    } 

    pub fn expect_string(&self) -> &'a str {
        if let Bencode::String(str) = self {
            str
        } else {
            panic!("Expected String")
        }
    } 

    pub fn expect_bytes(&self) -> &'a [u8] {
        if let Bencode::Bytes(b)= self {
            b
        } else {
            panic!("Expected Bytes")
        }
    } 

    pub fn expect_list(&self) -> &Vec<Bencode<'a>> {
        if let Bencode::List(l)= self {
            l
        } else {
            panic!("Expected Int")
        }
    } 
}



pub fn parse_bencode(input: &[u8]) -> ParseResult<'_> {
    parse_item(input, 0)
}

fn parse_item(input: &[u8], mut pos: usize) -> ParseResult<'_> {
    if pos >= input.len() {
        return Err("Unexpected end of input".into());
    }

    match input[pos] {
        // parse the integer
        b'i' => {
            pos += 1;
            let start = pos;

            while input[pos] != b'e' && pos < input.len() {
                pos += 1;
            }

            if pos == input.len() {
                return Err("Unterminated integer".into());
            }

            let num_str =
                std::str::from_utf8(&input[start..pos]).map_err(|_| "Invalid utf-8 integer")?;
            let integer: i64 = num_str.parse().map_err(|_| "Invalid integer")?;
            Ok((Bencode::Int(integer), pos + 1))
        }
        // parse the list
        b'l' => {
            pos += 1;
            let mut items = Vec::new();
            while pos < input.len() && input[pos] != b'e' {
                let (item, new_pos) = parse_item(input, pos)?;
                pos = new_pos;
                items.push(item);
            }
            if pos == input.len() {
                return Err("Unterminated list".into());
            }
            Ok((Bencode::List(items), pos + 1))
        }
        // parse the dictionary
        b'd' => {
            let dict_start = pos;
            pos += 1;
            let mut dict = BTreeMap::new();
            while pos < input.len() && input[pos] != b'e' {
                let (key, new_pos) = parse_item(input, pos)?;
                pos = new_pos;

                let key_bytes = match key {
                    Bencode::String(bytes) => bytes,
                    _ => return Err("Dictionary key must be a string".into()),
                };

                let (val, new_pos) = parse_item(input, pos)?;
                pos = new_pos;

                dict.insert(key_bytes, val);
            }
            if pos == input.len() {
                return Err("Unterminated list".into());
            }

            let dict_end = pos + 1;
            
            Ok((
                Bencode::Dict {
                    data: dict,
                    start: dict_start,
                    end: dict_end,
                },
                pos + 1,
            ))
        }
        // parse the string
        b'0'..=b'9' => {
            let start = pos;
            while input[pos] != b':' && pos < input.len() {
                pos += 1;
            }
            if pos == input.len() {
                return Err("Unterminated string length".into());
            }

            let len_str = std::str::from_utf8(&input[start..pos])
                .map_err(|_| "Invalid utf-8 in string length")?;
            let len: usize = len_str.parse().map_err(|_| "Invalid string length")?;

            pos += 1; // skip the ':'
            if pos + len > input.len() {
                return Err("String extends past end of input".into());
            }

            match std::str::from_utf8(&input[pos..pos + len]) {
                Ok(str) => return Ok((Bencode::String(str), pos + len)),
                Err(_) => {
                    let data = &input[pos..pos + len];
                    return Ok((Bencode::Bytes(data), pos + len));
                }
            }
        }
        _ => Err(format!("Unexpected byte at pos {}: {}", pos, input[pos])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_integer() {
        let (val, end) = parse_bencode(b"i10e").unwrap();
        assert_eq!(val, Bencode::Int(10));
        assert_eq!(end, 4)
    }

    #[test]
    fn test_string() {
        let (val, _) = parse_bencode(b"4:spam").unwrap();
        assert_eq!(val, Bencode::String("spam"));
    }

    #[test]
    fn test_list() {
        let (val, _) = parse_bencode(b"l4:spam4:eggse").unwrap();
        assert_eq!(
            val,
            Bencode::List(vec![
                Bencode::String("spam"),
                Bencode::String("eggs"),
                // Bencode::Int(123)
            ])
        );
    }

    #[test]
    fn test_dict() {
        let (val, _) = parse_bencode(b"d3:cow3:moo4:spam4:eggse").unwrap();
        if let Bencode::Dict { data, .. } = val {
            assert_eq!(data["cow"], Bencode::String("moo"));
            assert_eq!(data["spam"], Bencode::String("eggs"));
        } else {
            panic!("expected dict");
        }
    }
}

use std::fmt;

impl<'a> fmt::Display for Bencode<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.fmt_with_indent(f, 0)
    }
}

impl<'a> Bencode<'a> {
    fn fmt_with_indent(&self, f: &mut fmt::Formatter<'_>, indent: usize) -> fmt::Result {
        let indent_str = "  ".repeat(indent);

        match self {
            Bencode::Int(n) => write!(f, "{}", n),
            Bencode::String(str) => {
                write!(f, "\"{}\"", str)
            }
            Bencode::List(items) => {
                if items.is_empty() {
                    write!(f, "[]")
                } else {
                    writeln!(f, "[")?;
                    for (i, item) in items.iter().enumerate() {
                        write!(f, "{}  ", indent_str)?;
                        item.fmt_with_indent(f, indent + 1)?;
                        if i < items.len() - 1 {
                            writeln!(f, ",")?;
                        } else {
                            writeln!(f)?;
                        }
                    }
                    write!(f, "{}]", indent_str)
                }
            }
            Bencode::Dict { data: map, .. } => {
                if map.is_empty() {
                    write!(f, "{{}}")
                } else {
                    writeln!(f, "{{")?;
                    let entries: Vec<_> = map.iter().collect();
                    for (i, (key, value)) in entries.iter().enumerate() {
                        write!(f, "{}  ", indent_str)?;

                        write!(f, "\"{}\": ", key)?;
                        // 格式化值
                        value.fmt_with_indent(f, indent + 1)?;

                        if i < entries.len() - 1 {
                            writeln!(f, ",")?;
                        } else {
                            writeln!(f)?;
                        }
                    }
                    write!(f, "{}}}", indent_str)
                }
            }
            Bencode::Bytes(_items) => {
                write!(f, "binary data...")
            }
        }
    }
}

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn test_display_nested() {
        let mut dict = BTreeMap::new();
        dict.insert("name", Bencode::String("test.torrent"));
        dict.insert("size", Bencode::Int(1024));
        dict.insert(
            "files",
            Bencode::List(vec![
                Bencode::String("file1.txt"),
                Bencode::String("file2.txt"),
            ]),
        );

        let bencode = Bencode::Dict {
            data: dict,
            start: 0,
            end: 0,
        };
        println!("{}", bencode);
    }
}

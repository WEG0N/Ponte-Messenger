//! Arquivo de mídia cifrado em disco (Fase 6). A mídia baixada nunca fica aberta no disco.
//!
//! - Cifra: AES-256-CTR (RustCrypto), com uma chave por arquivo derivada da chave mestra (HKDF, `media/<id>`) e IV
//!   aleatório no cabeçalho. O CTR permite ler e gravar em qualquer posição: o download em partes da biblioteca
//!   (que reposiciona e trunca) e a leitura parcial (Range) do player de vídeo funcionam sem decifrar tudo.
//! - Integridade: a biblioteca confere o SHA-256 do conteúdo durante o download. Aqui o objetivo é sigilo em disco
//!   (ADR 0003), no mesmo nível do banco cifrado.
//!
//! Formato: `PMF1` (4 bytes) + IV (16 bytes) + conteúdo cifrado.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use aes::Aes256;
use ctr::cipher::{KeyIvInit, StreamCipher, StreamCipherSeek};
use zeroize::Zeroizing;

use crate::MasterKey;

type Aes256Ctr = ctr::Ctr128BE<Aes256>;

const MAGIC: &[u8; 4] = b"PMF1";
const HEADER: u64 = 20;

pub struct EncFile {
    f: File,
    key: Zeroizing<[u8; 32]>,
    iv: [u8; 16],
    pos: u64,
}

impl std::fmt::Debug for EncFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EncFile").field("pos", &self.pos).finish()
    }
}

fn file_key(master: &MasterKey, file_id: &str) -> Zeroizing<[u8; 32]> {
    master.derive(&format!("media/{file_id}"))
}

impl EncFile {
    /// Cria (ou recria, vazio) o arquivo cifrado.
    pub fn create(path: &Path, master: &MasterKey, file_id: &str) -> io::Result<Self> {
        let mut f = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)?;
        let iv: [u8; 16] = rand::random();
        f.write_all(MAGIC)?;
        f.write_all(&iv)?;
        Ok(Self {
            f,
            key: file_key(master, file_id),
            iv,
            pos: 0,
        })
    }

    /// Abre um arquivo existente para leitura (e escrita).
    pub fn open(path: &Path, master: &MasterKey, file_id: &str) -> io::Result<Self> {
        let mut f = OpenOptions::new().read(true).write(true).open(path)?;
        let mut head = [0u8; HEADER as usize];
        f.read_exact(&mut head)?;
        if &head[..4] != MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "não é um arquivo de mídia do Ponte",
            ));
        }
        let mut iv = [0u8; 16];
        iv.copy_from_slice(&head[4..]);
        Ok(Self {
            f,
            key: file_key(master, file_id),
            iv,
            pos: 0,
        })
    }

    /// Tamanho do conteúdo (sem o cabeçalho).
    pub fn len(&self) -> io::Result<u64> {
        Ok(self.f.metadata()?.len().saturating_sub(HEADER))
    }

    pub fn is_empty(&self) -> io::Result<bool> {
        Ok(self.len()? == 0)
    }

    /// Corta o conteúdo em `len` bytes.
    pub fn set_len(&mut self, len: u64) -> io::Result<()> {
        self.f.set_len(HEADER + len)
    }

    /// Grava no disco (antes de considerar o download concluído).
    pub fn sync(&self) -> io::Result<()> {
        self.f.sync_all()
    }

    fn xor_at(&self, pos: u64, buf: &mut [u8]) -> io::Result<()> {
        let mut c = Aes256Ctr::new(&(*self.key).into(), &self.iv.into());
        c.try_seek(pos).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "posição fora do alcance da cifra",
            )
        })?;
        c.apply_keystream(buf);
        Ok(())
    }
}

impl Read for EncFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.f.seek(SeekFrom::Start(HEADER + self.pos))?;
        let n = self.f.read(buf)?;
        self.xor_at(self.pos, &mut buf[..n])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Write for EncFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut enc = buf.to_vec();
        self.xor_at(self.pos, &mut enc)?;
        self.f.seek(SeekFrom::Start(HEADER + self.pos))?;
        self.f.write_all(&enc)?;
        self.pos += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.f.flush()
    }
}

impl Seek for EncFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let new = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.len()?.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        }
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "posição inválida"))?;
        self.pos = new;
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("ponte-media-{}-{name}", std::process::id()))
    }

    #[test]
    fn roundtrip_with_seeks_partial_reads_and_truncate() {
        let key = MasterKey::generate();
        let p = tmp("rt");
        let data: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
        {
            let mut f = EncFile::create(&p, &key, "ARQ1").unwrap();
            // Grava fora de ordem, como um download que reposiciona.
            f.seek(SeekFrom::Start(100_000)).unwrap();
            f.write_all(&data[100_000..]).unwrap();
            f.seek(SeekFrom::Start(0)).unwrap();
            f.write_all(&data[..100_000]).unwrap();
            f.seek(SeekFrom::End(0)).unwrap();
            f.write_all(b"lixo extra").unwrap(); // o fim que o truncamento remove
            f.set_len(data.len() as u64).unwrap();
            f.sync().unwrap();
        }
        let raw = std::fs::read(&p).unwrap();
        assert_eq!(raw.len() as u64, HEADER + data.len() as u64);
        assert!(
            !raw.windows(64).any(|w| w == &data[1000..1064]),
            "conteúdo não pode ficar aberto no disco"
        );

        let mut f = EncFile::open(&p, &key, "ARQ1").unwrap();
        assert_eq!(f.len().unwrap(), data.len() as u64);
        let mut all = vec![];
        f.read_to_end(&mut all).unwrap();
        assert_eq!(all, data);
        // Leitura parcial (Range) no meio do arquivo.
        let mut part = vec![0u8; 5_000];
        f.seek(SeekFrom::Start(123_457)).unwrap();
        f.read_exact(&mut part).unwrap();
        assert_eq!(part, data[123_457..128_457]);

        // Outro id (ou outra chave) não decifra.
        let mut other = EncFile::open(&p, &key, "ARQ2").unwrap();
        let mut wrong = vec![0u8; 64];
        other.read_exact(&mut wrong).unwrap();
        assert_ne!(wrong, data[..64]);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn rejects_foreign_files() {
        let p = tmp("foreign");
        std::fs::write(&p, b"qualquer coisa que nao e midia").unwrap();
        assert!(EncFile::open(&p, &MasterKey::generate(), "X").is_err());
        let _ = std::fs::remove_file(&p);
    }
}

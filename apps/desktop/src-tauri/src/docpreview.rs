//! Prévia de PDF no painel de mídia: a primeira página desenhada pelo leitor de PDF do próprio Windows
//! (`Windows.Data.Pdf`). O arquivo é decifrado só na memória; nada vai para o disco nem sai do computador.

use std::io::Read as _;

use tauri::State;

use crate::Core;

/// Maior PDF que a prévia lê (decifrado na memória).
const MAX_PDF: u64 = 60 * 1024 * 1024;
/// Largura da imagem da página.
const WIDTH: u32 = 600;

/// É um PDF? Pelo tipo informado ou, sem ele, pela extensão do nome.
pub fn is_pdf(mime: Option<&str>, name: Option<&str>) -> bool {
    mime.is_some_and(|m| m.eq_ignore_ascii_case("application/pdf"))
        || name.is_some_and(|n| n.to_ascii_lowercase().ends_with(".pdf"))
}

/// A primeira página do PDF em PNG.
#[cfg(windows)]
pub fn first_page_png(pdf: &[u8], width: u32) -> windows::core::Result<Vec<u8>> {
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
    let input = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&input)?;
    w.WriteBytes(pdf)?;
    w.StoreAsync()?.join()?;
    w.FlushAsync()?.join()?;
    w.DetachStream()?;
    input.Seek(0)?;
    let doc = PdfDocument::LoadFromStreamAsync(&input)?.join()?;
    let page = doc.GetPage(0)?;
    let opts = PdfPageRenderOptions::new()?;
    opts.SetDestinationWidth(width)?;
    let out = InMemoryRandomAccessStream::new()?;
    // Sem codificador escolhido, a página sai em PNG.
    page.RenderWithOptionsToStreamAsync(&out, &opts)?.join()?;
    let size = u32::try_from(out.Size()?).unwrap_or(u32::MAX);
    let r = DataReader::CreateDataReader(&out.GetInputStreamAt(0)?)?;
    r.LoadAsync(size)?.join()?;
    let mut buf = vec![0u8; size as usize];
    r.ReadBytes(&mut buf)?;
    Ok(buf)
}

/// Prévia de um documento recebido ou enviado: a primeira página, se for PDF (baixa o arquivo se preciso).
/// `null` quando não é PDF.
#[tauri::command]
#[specta::specta]
pub(crate) async fn document_preview(
    core: State<'_, Core>,
    jid: String,
    id: String,
) -> Result<Option<String>, String> {
    let (j, i) = (jid.clone(), id.clone());
    let (media, _) = crate::ipc::with_db(&core, move |c| ponte_sync::media_ref(c, &j, &i))
        .await?
        .ok_or("esta mensagem não tem mídia")?;
    if !is_pdf(media.mimetype.as_deref(), media.file_name.as_deref()) {
        return Ok(None);
    }
    let file = crate::media::ensure_downloaded(&core, &jid, &id).await?;
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let path = crate::media::media_dir(&core).join(&file);
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        use base64::Engine as _;
        let f = ponte_security::media_file::EncFile::open(&path, &key, &file)
            .map_err(|e| e.to_string())?;
        let mut pdf = vec![];
        f.take(MAX_PDF)
            .read_to_end(&mut pdf)
            .map_err(|e| e.to_string())?;
        #[cfg(windows)]
        {
            let png = first_page_png(&pdf, WIDTH)
                .map_err(|_| "não deu para abrir este PDF".to_owned())?;
            Ok(Some(format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(png)
            )))
        }
        #[cfg(not(windows))]
        {
            let _ = (pdf, WIDTH);
            Ok(None)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_pdf_by_type_or_name() {
        assert!(is_pdf(Some("application/pdf"), None));
        assert!(is_pdf(None, Some("Contrato FINAL.PDF")));
        assert!(!is_pdf(Some("image/png"), Some("foto.png")));
        assert!(!is_pdf(None, None));
    }

    /// Um PDF mínimo de verdade (uma página com um retângulo) vira um PNG da largura pedida.
    #[cfg(windows)]
    #[test]
    fn renders_first_page_of_a_pdf() {
        let png = first_page_png(&tiny_pdf(), 200).expect("PDF desenhado");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']), "PNG");
        let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        assert_eq!(w, 200);
        assert!(first_page_png(b"isto nao e um pdf", 200).is_err());
    }

    /// PDF de uma página, montado com a tabela de referências certa.
    fn tiny_pdf() -> Vec<u8> {
        let content = "0 0 1 rg 20 20 100 60 re f";
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>".to_owned(),
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offs = vec![];
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
        for o in offs {
            out.extend(format!("{o:010} 00000 n \n").bytes());
        }
        out.extend(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objs.len() + 1
            )
            .bytes(),
        );
        out
    }
}
